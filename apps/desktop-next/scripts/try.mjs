// `npm run try`: from a fresh clone to the running app, beside an installed Nexus. It says what is
// missing in plain words, and does the rest itself. It needs nothing installed but Node, so it imports only Node.
//
//   npm run try                    with the usual Nexus server
//   npm run try -- --demo          with made-up data: no sign-in, no agent, nothing of yours read or written
//   npm run try -- --check         says what is there and what is missing, and starts nothing
//   npm run try -- --gateway <url> [Electron's flags]   with a fake server (tests)
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, existsSync, lstatSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gunzipSync } from 'node:zlib'
import { get, stateOf } from './get.mjs'

const root = dirname(dirname(fileURLToPath(import.meta.url)))
const at = (...parts) => join(root, ...parts)
const args = process.argv.slice(2)
const onlyCheck = args.includes('--check')
const demo = args.includes('--demo')
/** Tests only: a fake server, and flags for Electron. A real sign-in never runs with Chromium's sandbox off. */
const fake = args.includes('--gateway') ? { url: args[args.indexOf('--gateway') + 1] ?? '', flags: args.slice(args.indexOf('--gateway') + 2) } : undefined
if (fake && !/^http:\/\/127\.0\.0\.1:\d+/.test(fake.url)) {
  console.log('✗ --gateway is for a fake server on this computer: http://127.0.0.1:<port>')
  process.exit(1)
}
const { platform, arch } = process

/** The engine that Nexus publishes by itself, for Linux only. The sums are those of the release's own SHA256SUMS. */
const ENGINE = {
  version: '0.15.3-beta.6',
  x64: ['x86_64', 'e3385e28178427e25a98bbbd54b9a40866501a7bf859ef0024f105820f9f37c8'],
  arm64: ['aarch64', '562a2c2dcf76b283ad10e8898c9bcf5ececde8602e5eef0308c64bba9db217d9'],
}

const say = (mark, text) => console.log(`${mark} ${text}`)
const stop = (text) => {
  say('✗', text)
  process.exit(1)
}

function checkNode() {
  const [major, minor] = process.versions.node.split('.').map(Number)
  if (major > 22 || (major === 22 && minor >= 12)) return say('✓', `Node ${process.versions.node}`)
  stop(`Node ${process.versions.node} is too old. This app needs Node 22.12 or newer: https://nodejs.org`)
}

/** npm's own variables stay out: this npm run is not the one it starts. */
const clean = () => Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(npm_|NEXUS_|ELECTRON_|INIT_CWD$)/i.test(name)))

/**
 * The parts for this system that are not here. npm leaves such a part out without a word when its download fails, and
 * the build then breaks on something that says nothing of it.
 */
function missingParts() {
  const { packages } = JSON.parse(readFileSync(at('package-lock.json'), 'utf8'))
  const fits = (wanted, mine) => !wanted || wanted.includes(mine)
  return Object.entries(packages)
    .filter(([path, one]) => one.optional && one.os && fits(one.os, platform) && fits(one.cpu, arch) && (!one.libc || one.libc.includes('glibc')) && !existsSync(at(path, 'package.json')))
    .map(([path]) => path.split('node_modules/').at(-1))
}

function install() {
  const done = at('node_modules', '.package-lock.json')
  // A checkout that borrows the packages of another must not empty them.
  if (lstatSync(at('node_modules'), { throwIfNoEntry: false })?.isSymbolicLink()) return say('✓', 'Packages')
  const whole = () => existsSync(done) && statSync(done).mtimeMs >= statSync(at('package-lock.json')).mtimeMs && missingParts().length === 0
  if (whole()) return say('✓', 'Packages')
  if (onlyCheck) return say('·', 'Packages: not all here yet. The first start gets them (about 800 MB on the disk).')
  const npm = process.env.npm_execpath
  const words = ['ci', '--no-audit', '--no-fund', '--loglevel=error', '--fetch-retries=5']
  for (const again of [false, true]) {
    say('·', again ? 'Not everything arrived. Trying once more, with what did…' : 'Getting the packages (about 800 MB, some minutes the first time)…')
    const { status } = npm ? spawnSync(process.execPath, [npm, ...words], { cwd: root, stdio: 'inherit', env: clean() }) : spawnSync(`npm ${words.join(' ')}`, { cwd: root, stdio: 'inherit', shell: true, env: clean() })
    if (status !== 0 && !again) continue
    if (status !== 0) stop('The packages could not be installed. The lines above say why. Try again when the network is back.')
    if (missingParts().length === 0) return say('✓', 'Packages')
  }
  say('!', `These did not arrive: ${missingParts().join(', ')}. If the app does not start, run this again on a better network.`)
}

// ---- The engine ------------------------------------------------------------------------------------------------

const oldest = () => /OLDEST_ENGINE = '([^']+)'/.exec(readFileSync(at('src', 'host', 'local.ts'), 'utf8'))[1]
const parts = (version) => {
  const [, a, b, c, beta] = /^(\d+)\.(\d+)\.(\d+)(?:-[a-z]+\.?(\d+))?/i.exec(version) ?? []
  return [a, b, c, beta ?? Infinity].map(Number)
}
const older = (one, other) => {
  const [mine, theirs] = [parts(one), parts(other)]
  const i = mine.findIndex((part, i) => part !== theirs[i])
  return i >= 0 && mine[i] < theirs[i]
}
const NO_ENGINE = 'The app still opens, without sessions on this computer.'

/** The installed Nexus app and its version. It is only looked at: running it would open it. */
function installedNexus() {
  if (platform === 'darwin') {
    for (const app of ['/Applications/Nexus.app', join(homedir(), 'Applications', 'Nexus.app')]) {
      if (!existsSync(join(app, 'Contents', 'MacOS', 'nexus-desktop-gpui'))) continue
      const plist = readFileSync(join(app, 'Contents', 'Info.plist'), 'utf8')
      return { version: /CFBundleShortVersionString<\/key>\s*<string>([^<]+)/.exec(plist)?.[1] }
    }
  }
  if (platform === 'win32' && existsSync(join(process.env.LOCALAPPDATA ?? '', 'Programs', 'Nexus', 'nexus-desktop-gpui.exe'))) {
    try {
      const out = execFileSync('reg', ['query', 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\NexusGPUI', '/v', 'DisplayVersion'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] })
      return { version: /REG_SZ\s+(\S+)/.exec(out)?.[1] }
    } catch {
      return {}
    }
  }
}

async function engine() {
  if (process.env.NEXUS_HOST_BINARY) return say('✓', `Engine: ${process.env.NEXUS_HOST_BINARY}`)
  const mine = at('resources', 'bin', platform === 'win32' ? 'nexus-host.exe' : 'nexus-host')
  const mark = `${mine}.version`
  // `own`: somebody built it here (`npm run host:build`).
  if (stateOf('engine') === 'own') return say('✓', 'Engine: the one you built, in resources/bin')
  if (stateOf('engine') === 'right') return say('✓', 'Engine')
  if (onlyCheck) return say('·', 'Engine: the first start gets it from GitHub, through your `gh` sign-in (25 MB). Without one it takes what Nexus has published.')
  const { problem } = get({ say: (text) => say('·', text) })
  if (!problem) return say('✓', 'Engine')
  say('!', problem)
  if (existsSync(mine)) return say('✓', 'Engine: still the one from before')
  if (platform === 'linux') {
    if (!ENGINE[arch]) return say('!', `Engine: none for ${arch}. ${NO_ENGINE}`)
    const [name, sum] = ENGINE[arch]
    say('·', `Getting the engine, nexus-host ${ENGINE.version} (17 MB)…`)
    try {
      const answer = await fetch(`https://github.com/nexus-xyz/nexus/releases/download/v${ENGINE.version}/nexus-host_${ENGINE.version}_linux-${name}.gz`, { signal: AbortSignal.timeout(300_000) })
      if (!answer.ok) throw new Error(`the server answered ${answer.status}`)
      const packed = Buffer.from(await answer.arrayBuffer())
      if (createHash('sha256').update(packed).digest('hex') !== sum) throw new Error('it is not the file that was released')
      mkdirSync(dirname(mine), { recursive: true })
      writeFileSync(`${mine}.new`, gunzipSync(packed))
      chmodSync(`${mine}.new`, 0o755)
      renameSync(`${mine}.new`, mine)
      writeFileSync(mark, ENGINE.version)
      return say('✓', `Engine: nexus-host ${ENGINE.version}`)
    } catch (error) {
      return say('!', `Engine: could not get it (${error.message}). ${NO_ENGINE}`)
    }
  }
  const needs = oldest()
  const nexus = installedNexus()
  if (!nexus) return say('!', `Engine: no installed Nexus app was found. ${NO_ENGINE}`)
  if (!nexus.version) return say('·', 'Engine: the installed Nexus app. Its version could not be read; the app says so if it is too old.')
  if (older(nexus.version, needs)) return say('!', `Engine: the installed Nexus is ${nexus.version}, and this app needs ${needs} or newer. In Nexus: Settings › App › Beta, then update. ${NO_ENGINE}`)
  say('✓', `Engine: the one inside your installed Nexus ${nexus.version}, with a folder of its own`)
}

// ---- Build and start -------------------------------------------------------------------------------------------

const git = (...words) => {
  try {
    return execFileSync('git', words, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {
    return undefined
  }
}

function build() {
  const mark = at('out', 'try-build')
  const now = git('rev-parse', 'HEAD')
  if (now && git('status', '--porcelain') === '' && existsSync(mark) && readFileSync(mark, 'utf8') === now) return say('✓', 'App')
  if (onlyCheck) return say('·', 'App: the next start builds it (under a minute).')
  say('·', 'Building the app…')
  const { status, stdout, stderr } = spawnSync(process.execPath, [at('node_modules', 'electron-vite', 'bin', 'electron-vite.js'), 'build', '--logLevel', 'warn'], { cwd: root, encoding: 'utf8', env: clean() })
  if (status !== 0) stop(`The build failed:\n${stdout}${stderr}`)
  if (now) writeFileSync(mark, now)
  say('✓', 'App')
}

/** Electron's program. The package gets it on first use. */
function electron() {
  const program = execFileSync(process.execPath, ['-e', 'process.stdout.write("\\n" + require("electron"))'], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], env: clean() })
    .split('\n')
    .at(-1)
  if (platform !== 'linux') return program
  const missing = [...new Set((spawnSync('ldd', [program], { encoding: 'utf8' }).stdout ?? '').split('\n').flatMap((line) => (line.includes('not found') ? [line.trim().split(' ')[0]] : [])))]
  if (missing.length > 0) stop(`This Linux lacks what Chromium needs: ${missing.join(', ')}. Install them with your package manager.`)
  const helper = join(dirname(program), 'chrome-sandbox')
  const { uid, mode } = statSync(helper)
  const read = (path) => (existsSync(path) ? readFileSync(path, 'utf8').trim() : undefined)
  const closed = read('/proc/sys/kernel/apparmor_restrict_unprivileged_userns') === '1' || read('/proc/sys/kernel/unprivileged_userns_clone') === '0' || read('/proc/sys/user/max_user_namespaces') === '0'
  if (closed && !((fake || demo) && args.includes('--no-sandbox')) && !(uid === 0 && mode & 0o4000)) stop(`This Linux lets no app make its own sandbox. Give Chromium's helper that right once, then run this again:\n\n  sudo chown root '${helper}' && sudo chmod 4755 '${helper}'\n`)
  return program
}

function start(program) {
  // Nothing of the installed Nexus, of npm or of a terminal in Nexus: a key in NEXUS_API_KEY would sign this app in.
  const env = clean()
  const path = Object.keys(env).find((name) => name.toUpperCase() === 'PATH')
  if (path) env[path] = env[path].split(delimiter).filter((dir) => !/[\\/]node_modules[\\/]\.bin$|[\\/]node-gyp-bin$/.test(dir)).join(delimiter)
  if (process.env.NEXUS_HOST_BINARY) env.NEXUS_HOST_BINARY = process.env.NEXUS_HOST_BINARY
  if (fake) env.NEXUS_URL = fake.url
  say('✓', 'Starting. Keep this terminal open: closing it closes the app.')
  const app = spawn(program, [...(fake?.flags ?? []), '.'], { cwd: root, stdio: 'inherit', env })
  // The terminal gives Ctrl+C to the app too. Passed on, it comes a second time, and that ends the app at once: before
  // it asks about agents at work, and before its page writes the last words.
  process.on('SIGINT', () => {})
  process.on('SIGTERM', () => app.kill('SIGTERM'))
  app.on('close', (code) => process.exit(code ?? 0))
}

/** The made-up server that `--demo` talks to. */
function fakeServer() {
  if (['own', 'right'].includes(stateOf('fake'))) return say('✓', 'Made-up server')
  if (onlyCheck) return say('·', 'Made-up server: the first start gets it from GitHub, through your `gh` sign-in (25 MB).')
  const { problem } = get({ say: (text) => say('·', text) })
  if (stateOf('fake') === 'none') stop(problem)
  say(problem ? '!' : '✓', problem ? `${problem} The made-up server is still the one from before.` : 'Made-up server')
}

/** The built app on a made-up world (dev/electron.ts), with a home of its own that goes away when it closes. */
function startDemo() {
  say('✓', 'Starting with made-up data. No sign-in, and no real agent answers. Keep this terminal open.')
  const app = spawn(process.execPath, [at('node_modules', 'tsx', 'dist', 'cli.mjs'), at('dev', 'electron.ts'), '--built', ...args.slice(args.indexOf('--demo') + 1)], { cwd: root, stdio: 'inherit', env: { ...clean(), ...(process.env.NEXUS_FAKE_SERVE && { NEXUS_FAKE_SERVE: process.env.NEXUS_FAKE_SERVE }) } })
  process.on('SIGINT', () => {})
  process.on('SIGTERM', () => app.kill('SIGTERM'))
  app.on('close', (code) => process.exit(code ?? 0))
}

checkNode()
install()
if (demo) fakeServer()
else await engine()
build()
if (!onlyCheck) {
  const program = electron()
  if (demo) startDemo()
  else start(program)
}
