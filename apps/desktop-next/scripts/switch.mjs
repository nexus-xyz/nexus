// Does the app that people have today (GPUI) become this one by its own updater, and does everything come along? For
// .github/workflows/desktop-next-switch.yml. It takes the released app, installs it as a person does, and only points its updater to
// this computer (switch/older.mjs). Then it works in it with mouse and keys: a session, an agent at work, a schedule. An
// earlier version first becomes the last one of today's app, which looks at the system. That one takes nothing that is
// wrong or too new for the system. The right one is installed when Restart is pressed. Then this app is there in its
// place, with everything, and updates itself once more.
//
//   node scripts/switch.mjs [<an earlier released package> <its version>] <the last one: .dmg, .exe or .tar.xz> <its version> [Electron's flags]
//
// SWITCH_CHANNEL: beta (the usual) or stable, as the person has it in the older app. A stable version may be on beta too.
// First: node scripts/switch/pack.mjs. It installs a program and uses the real folders of whoever runs it, so only CI
// may, or somebody who made a home for it: SWITCH_HOME=$HOME.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { copyFileSync, createReadStream, existsSync, mkdirSync, readdirSync, readFileSync, readlinkSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir, tmpdir } from 'node:os'
import { basename, delimiter, dirname, join, resolve } from 'node:path'
import { Transform } from 'node:stream'
import { DatabaseSync } from 'node:sqlite'
import { setTimeout as wait } from 'node:timers/promises'
import { ask, engine, madeFolders, startApp, until } from './packed.mjs'
import { madeUpKey, signFile } from './release/statement.mjs'
import { SYSTEMS } from './release/systems.mjs'
import { CHANNELS, redirect } from './switch/older.mjs'
import { key as pressKey, namesSeen, picture, pictures, press, pressBox, settings, type, windowOf } from './switch/screen.mjs'

const { platform, env } = process
const home = homedir()
if (env.CI !== 'true' && env.SWITCH_HOME !== home) throw new Error('Only on a computer of GitHub, or in a home that was made for it: it installs an app, and uses the real folders of the app.')
const [mac, windows] = [platform === 'darwin', platform === 'win32']
const packages = process.argv.slice(2).filter((word) => !word.startsWith('--'))
const flags = process.argv.slice(2).filter((word) => word.startsWith('--'))
const [last, LAST] = packages.slice(-2)
const [released, OLD] = packages
/** An earlier version comes first. */
const steps = packages.length > 2
const SITE = resolve('switched', 'site')
const CHANNEL = env.SWITCH_CHANNEL ?? 'beta'
const { place: PLACE, feed: FEED, first: FIRST, next: NEXT } = CHANNELS[CHANNEL]
/** What the pictures of this run are called. */
const SHOT = CHANNEL === 'beta' && !OLD.includes('-') ? `${OLD}-on-beta` : OLD
const { public: key, secret } = JSON.parse(readFileSync('switched/key.json', 'utf8'))
const [GATEWAY, TOKEN] = ['http://127.0.0.1:47831', 'nexus-trial-key']

const support = join(home, 'Library', 'Application Support')
const config = mac ? support : windows ? env.APPDATA : (env.XDG_CONFIG_HOME ?? join(home, '.config'))
const share = mac ? support : windows ? env.APPDATA : (env.XDG_DATA_HOME ?? join(home, '.local', 'share'))
const caches = mac ? join(home, 'Library', 'Caches') : windows ? env.LOCALAPPDATA : (env.XDG_CACHE_HOME ?? join(home, '.cache'))
const PROGRAM = 'nexus-desktop-gpui'
const NEW_ID = 'xyz.nexus.desktop-electron'
const was = { data: join(share, 'xyz.nexus.desktop'), own: join(config, PROGRAM), updates: join(caches, PROGRAM, 'updates') }
const is = { data: mac ? join(support, `${NEW_ID}.engine`) : windows ? join(env.LOCALAPPDATA, `${NEW_ID}.engine`) : join(share, NEW_ID), config: join(config, NEW_ID), user: join(config, 'Nexus Electron') }
const OLD_SERVICE = mac ? 'xyz.nexus.desktop-gpui' : 'xyz.nexus.desktop'

const say = (what) => console.log(`  ${what}`)
const proven = (what) => console.log(`✓ ${what}`)

// ── What it would ask outside ───────────────────────────────────────────────────────────────────────────────────────

const me = { tenant: { id: 't_trial', slug: 'trial', name: 'Trial' }, user: { id: 'u_trial', name: 'Trial', email: 'trial@example.com' } }
const ANSWERS = { '/v1/tenants/me': me, '/v1/auth/whoami': me, '/v1/orgs/settings': { agentSubscriptions: true }, '/v1/agents/sessions': { id: 'ags_trial' } }
const at = (version) => join(SITE, PLACE, version)
const [ID, END] = SYSTEMS[mac ? `mac-${process.arch}` : windows ? 'windows' : 'linux']
const LAST_FILE = `nexus-desktop-${LAST}-${END}`
/** What the feed of today's app has under `next`, by name. Only the first is as the switch writes it. */
async function offers() {
  const good = JSON.parse(readFileSync(join(at(FIRST), 'next.json'), 'utf8'))[ID]
  const file = basename(good.url)
  const plain = `timestamp:1\tfile:${file}\tversion:${FIRST}`
  return {
    good,
    damaged: good,
    "somebody else's": { ...good, signature: await signFile(madeUpKey().secret, join(at(FIRST), file), FIRST) },
    'not signed as the next app': { ...good, signature: await signFile(secret, join(at(FIRST), file), FIRST, plain) },
    'too new for this system': { ...good, minimumSystem: '99.0' },
    'silent about the system': { ...good, minimumSystem: undefined },
  }
}
const NEXTS = await offers()
/** Of `last`, as the made-up key signs it: made below, where an earlier version comes first. */
let ofLast = {}
/** What is offered: nothing, one of NEXTS to the older app, `gone` when it was taken away, and `next` to this one. An
 *  earlier version is offered `last`, with the good one under `next`, which it must not see. */
let offered
/** `latest.json`, the feed of today's app. The beta's has a beta, also for whoever is on a stable version that is newer. */
const todays = () => JSON.stringify({ version: CHANNEL === 'beta' && !LAST.includes('-') ? '0.15.3-beta.9' : LAST, readsNext: true, notes: '', pub_date: '2026-12-28T00:00:00Z', channel: CHANNEL, commit: 'c', platforms: ofLast, ...(offered !== 'gone' && { next: { [ID]: NEXTS[offered] ?? NEXTS.good } }), downloads: {} })
let feeds = 0
let fetched = 0
/** What happens to the next download of the older app: `cut` halfway, then perhaps `gone` from the feed, or `slow`, so that it needs longer than that app
 *  waits (10 minutes in all). It asks for the whole file again by itself, at first after a minute. */
let trouble
const troubles = []
let asks = 0
const asked = []
createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url, 'http://x').pathname)
  asked.push(path)
  const send = (code, text) => response.writeHead(code, { 'content-type': 'application/json' }).end(text)
  if (ANSWERS[path] && request.headers.authorization === `Bearer ${TOKEN}`) return send(200, JSON.stringify(ANSWERS[path]))
  const name = path.startsWith(`/feed/${PLACE}/`) && path.slice(`/feed/${PLACE}/`.length)
  if (name === 'latest.json' && offered && offered !== 'next') {
    feeds++
    return send(200, todays())
  }
  // The feed of this app is in a folder of its own (electron-builder.release.cjs).
  const file = name && (dirname(name) === FEED && /\/latest[-a-z]*\.yml$/.test(name) ? offered === 'next' && join(at(NEXT), basename(name)) : /^\d+\.\d+\.\d+(-beta\.\d+)?\/[^/]+$/.test(name) && join(SITE, PLACE, name))
  if (!file || !existsSync(file)) return send(404, '{"error":{"message":"not here"}}')
  const { size } = statSync(file)
  const [, from, to] = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? '') ?? []
  const start = Number(from ?? 0)
  const end = to ? Math.min(Number(to), size - 1) : size - 1
  response.writeHead(from ? 206 : 200, { 'content-length': end - start + 1, 'accept-ranges': 'bytes', ...(from && { 'content-range': `bytes ${start}-${end}/${size}` }) })
  const whole = !file.includes(FIRST) || offered !== 'damaged'
  response.once('close', () => say(`${request.method} ${basename(file)}: ${size} bytes, from ${start} to ${end}${response.writableFinished ? '' : ', and the app ended it'}`))
  const now = file.includes(FIRST) ? trouble : undefined
  if (now) {
    trouble = undefined
    troubles.push(now)
  }
  if (file.includes(FIRST) && !file.endsWith('.json')) asks++
  let [first, sent] = [true, 0]
  const reads = createReadStream(file, { start, end }).on('end', () => fetched++)
  response.once('close', () => reads.destroy())
  const line = new Transform({
    transform(part, _kind, pass) {
      if (first && !whole) part[Math.min(part.length - 1, 5_000)] ^= 1
      first = false
      sent += part.length
      if (now?.startsWith('cut') && sent > size / 2) {
        if (now === 'cut and gone') offered = 'gone'
        return void response.destroy()
      }
      if (now === 'slow') return void setTimeout(() => pass(null, part), (part.length / size) * 15 * 60_000)
      pass(null, part)
    },
  })
  reads.pipe(line).pipe(response)
}).listen(47831, '127.0.0.1')

// ── The app as it was released ──────────────────────────────────────────────────────────────────────────────────────

const quiet = (program, ...words) => execFileSync(program, words, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })
/** The Mac's app out of its disk image, pointed to this computer and signed as our made-up team. */
function macApp(image, app) {
  const disk = join(tmpdir(), 'released')
  const [device] = /^\/dev\/\S+/m.exec(quiet('hdiutil', 'attach', '-nobrowse', '-readonly', '-mountpoint', disk, image))
  mkdirSync(dirname(app), { recursive: true })
  quiet('ditto', join(disk, 'Nexus.app'), app)
  quiet('scripts/release/detach.sh', device)
  redirect(join(app, 'Contents', 'MacOS', PROGRAM), key)
  // Its own signature ended with the change. The rights that only our team has would keep it from opening.
  quiet('codesign', '--force', '--sign', env.CSC_NAME ?? '-', app)
}
/** Puts the last version of today's app into the feed. */
async function publishLast() {
  const to = join(at(LAST), LAST_FILE)
  mkdirSync(at(LAST), { recursive: true })
  rmSync(to, { force: true })
  if (mac) {
    // An update must be of the same team as the app, so the image is made again.
    const folder = join(tmpdir(), 'last')
    rmSync(folder, { recursive: true, force: true })
    macApp(last, join(folder, 'Nexus.app'))
    quiet('hdiutil', 'create', '-quiet', '-volname', 'Nexus', '-srcfolder', folder, '-format', 'UDZO', to)
  } else copyFileSync(last, to)
  ofLast = { [ID]: { url: `${GATEWAY}/feed/${PLACE}/${LAST}/${LAST_FILE}`, signature: await signFile(secret, to, LAST, `timestamp:1\tfile:${LAST_FILE}\tversion:${LAST}`) } }
}
/** Installs it where a person has it. Returns the program. */
function install() {
  if (mac) {
    const app = join(home, 'Applications', 'Nexus.app')
    macApp(released, app)
    return join(app, 'Contents', 'MacOS', PROGRAM)
  }
  if (windows) {
    execFileSync(released, ['/S'], { stdio: 'inherit' })
    const program = join(env.LOCALAPPDATA, 'Programs', 'Nexus', `${PROGRAM}.exe`)
    redirect(program, key)
    return program
  }
  const folder = join(home, 'my apps')
  mkdirSync(folder, { recursive: true })
  quiet('tar', '-xf', released, '-C', folder)
  const app = join(folder, readdirSync(folder).find((name) => name.startsWith('nexus-desktop-')))
  redirect(join(app, PROGRAM), key)
  quiet(join(app, 'install.sh'))
  return join(app, PROGRAM)
}
/** Someone is signed in, and past the first pages. */
async function settle() {
  mkdirSync(was.own, { recursive: true })
  writeFileSync(join(was.own, 'settings.json'), JSON.stringify({ gatewayUrl: GATEWAY, onboarding: { done: true }, ...(CHANNEL !== (OLD.includes('-') ? 'beta' : 'stable') && { updateChannel: CHANNEL }), theme: 'dark' }))
  if (platform === 'linux') {
    mkdirSync(join(config, 'xyz.nexus.desktop'), { recursive: true })
    return writeFileSync(join(config, 'xyz.nexus.desktop', 'vault.json'), JSON.stringify({ [GATEWAY]: TOKEN }), { mode: 0o600 })
  }
  if (mac) {
    // Both may read it: that both have one Apple team, which a made-up certificate lacks, is not what is tried here.
    quiet('security', 'add-generic-password', '-A', '-s', OLD_SERVICE, '-a', GATEWAY, '-w', TOKEN, 'trial.keychain-db')
    return
  }
  const { Entry } = await import('@napi-rs/keyring')
  new Entry(OLD_SERVICE, GATEWAY).setPassword(TOKEN)
}
/** Service and account of what both apps keep in the made-up keychain. `security` changes only the first of a service. */
const items = () =>
  execFileSync('security', ['dump-keychain', 'trial.keychain-db'], { encoding: 'utf8' })
    .split(/^keychain: /m)
    .map((item) => ['svce', 'acct'].map((what) => new RegExp(`"${what}"<blob>=(?:0x[0-9A-F]+ +)?"(.*)"$`, 'm').exec(item)?.[1]))
    .filter(([service, account]) => account !== undefined && [OLD_SERVICE, NEW_ID, 'Nexus Desktop Safe Storage'].includes(service))
/** On a Mac each program's code hash must be on the item's list, as they have no team. */
function mayRead(apps) {
  if (!mac) return
  const codes = apps.flatMap((app) => [app, ...readdirSync(join(app, 'Contents', 'Frameworks')).filter((name) => name.endsWith('.app')).map((name) => join(app, 'Contents', 'Frameworks', name))])
  const hashes = codes.map((path) => /^CDHash=(\w+)$/m.exec(spawnSync('codesign', ['--display', '--verbose=4', path], { encoding: 'utf8' }).stderr)[1])
  say(`the keychain has ${items().map((one) => one.join(' ')).join(', ')}`)
  for (const [service, account] of items()) execFileSync('security', ['set-generic-password-partition-list', '-s', service, '-a', account, '-S', ['apple-tool:', 'apple:', ...hashes.map((hash) => `cdhash:${hash}`)].join(','), '-k', env.TRIAL_KEYCHAIN_PASSWORD, 'trial.keychain-db'], { stdio: 'ignore' })
}

/** Who may read each item, as the keychain has it, and what it said last. No value is in it. */
function access() {
  if (!mac) return ''
  const whole = execFileSync('security', ['dump-keychain', '-a', 'trial.keychain-db'], { encoding: 'utf8', maxBuffer: 1 << 26 }).split(/^keychain: /m).filter((item) => item.includes(OLD_SERVICE))
  const partitions = whole.map((item) => item.replace(/description: ([0-9a-f]{40,})/g, (_, hex) => `description: ${[...Buffer.from(hex, 'hex').toString().matchAll(/<string>(.*?)<\/string>/g)].map(([, one]) => one).join(' ')}`))
  const heard = execFileSync('log', ['show', '--last', '4m', '--style', 'compact', '--predicate', 'process == "securityd" AND (eventMessage CONTAINS[c] "partition" OR eventMessage CONTAINS[c] "acl" OR eventMessage CONTAINS[c] "prompt")'], { encoding: 'utf8', maxBuffer: 1 << 26 })
  return `${partitions.join('\n')}\n${heard.slice(-6_000)}`
}

/** Which program stands in a question of the keychain: each one of ours, and what it does there now. */
function whoAsks() {
  if (!mac) return ''
  const all = execFileSync('ps', ['-axww', '-o', 'pid=,ppid=,lstart=,command='], { encoding: 'utf8' }).split('\n').filter((line) => /nexus|SecurityAgent/i.test(line) && !/Runner\.|\/bin\/(ba)?sh|scripts\//.test(line))
  const calls = all.map((line) => {
    try {
      const text = execFileSync('sample', [line.trim().split(/\s+/)[0], '1', '-mayDie'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], timeout: 20_000, maxBuffer: 1 << 28 })
      const found = [...new Set([...text.matchAll(/\b(Sec(?:Keychain|Item|KeychainItem)\w+|CSSM_\w+|securityd\w*|ucsp_client\w+|keyring\w*|nexus_\w+::\w+(?:::\w+)*)/g)].map(([, one]) => one))]
      return `${line}\n    in: ${found.slice(0, 40).join(', ') || 'no call of the keychain'}`
    } catch (error) {
      return `${line}\n    not looked at: ${error.message.split('\n')[0]}`
    }
  })
  return calls.join('\n')
}

const { bin, drop } = madeFolders()
const PATH = Object.keys(env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH'
let said = ''
let older
function openOlder(program) {
  older = spawn(program, [], { env: { ...env, [PATH]: `${bin}${delimiter}${env[PATH]}` }, stdio: ['ignore', 'pipe', 'pipe'] })
  older.stdout.on('data', (part) => (said += part))
  older.stderr.on('data', (part) => (said += part))
  return until('the window of the older app', () => older.exitCode === null && windowOf(older.pid))
}
/** Starts a session there. The stable one asks where it runs, and in which project: this computer, and none. */
async function begin(text, version = OLD) {
  if (version === '0.15.1') {
    pressBox(older.pid, 253, 16)
    await wait(2_000)
    pressBox(older.pid, 0, -41)
    await wait(500)
  }
  type(older.pid, text)
  await wait(500)
  pressKey(older.pid, 'Return')
  await wait(2_500)
  const there = () => rowsIn(was.data, USERS).some((row) => row.text === text)
  if (version !== '0.15.1' || there()) return
  // It asks for the project now, and "No project" is the first.
  pressKey(older.pid, 'Return')
  await wait(1_500)
  if (!there()) pressBox(older.pid, 23, -27)
  await wait(1_500)
  picture(`${SHOT}-begin`)
}
async function endOlder() {
  if (older.exitCode !== null) return
  const ended = new Promise((done) => older.once('exit', done))
  older.kill('SIGKILL')
  await ended
  await wait(1_000)
}

const rowsIn = (data, sql) => {
  const db = new DatabaseSync(join(data, 'workbench.sqlite3'), { readOnly: true })
  try {
    return db.prepare(sql).all()
  } finally {
    db.close()
  }
}
const USERS = "select t.title, t.status, e.thread_id, e.seq, json_extract(e.body, '$.text') as text from events e join threads t on t.id = e.thread_id where json_extract(e.body, '$.kind') = 'user'"
const answers = (data) => rowsIn(data, "select 1 from events where json_extract(body, '$.text') = 'All done.'").length

// ── And this one ────────────────────────────────────────────────────────────────────────────────────────────────────

const logged = () => (existsSync(join(is.user, 'logs', 'desktop.log')) ? readFileSync(join(is.user, 'logs', 'desktop.log'), 'utf8') : '')
const starts = (version) => logged().split(`started ${version} on`).length - 1
const running = (pid) => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}
/** Ends the one that the update started, as a crash would. Its engine is not asked, and works on. */
async function endThis() {
  if (windows) execFileSync('taskkill', ['/F', '/IM', `${PROGRAM}.exe`], { stdio: 'ignore' })
  else {
    const pid = Number(readlinkSync(join(is.user, 'SingletonLock')).split('-').at(-1))
    process.kill(pid, 'SIGKILL')
    await until('the end of the app', () => !running(pid), { limit: 10_000 })
  }
  await wait(3_000)
}
let app
let page
async function openThis(program, version) {
  app = await startApp(program, { bin, flags })
  page = await app.page()
  page.setDefaultTimeout(30_000)
  const { version: now } = await ask(page, 'app.info')
  if (now !== version) throw new Error(`It is ${now}, not ${version}.`)
  let state
  await app
    .until('the sign-in', async () => (state = await Promise.race([ask(page, 'host.state'), wait(2_000)]))?.auth.status === 'signed-in' && state.local.state === 'ready', 60_000)
    .catch((error) => Promise.reject(new Error(`${error.message} It says ${JSON.stringify(state)}`)))
}
const sessions = async () => (await engine(page, 'listSessions', {})).rows

/** The one before this check left its app there, and its folders. */
function clear() {
  for (const path of [was.data, was.own, was.updates, is.data, is.config, is.user, join(config, 'xyz.nexus.desktop'), join(share, PROGRAM), ...(windows ? [join(env.LOCALAPPDATA, 'Programs', 'Nexus')] : mac ? [join(home, 'Applications', 'Nexus.app')] : [join(home, 'my apps')])]) rmSync(path, { recursive: true, force: true, maxRetries: 5, retryDelay: 1_000 })
  if (!mac) return
  for (const [service, account] of items()) execFileSync('security', ['delete-generic-password', '-s', service, '-a', account, 'trial.keychain-db'], { stdio: 'ignore' })
}

try {
  clear()
  const program = install()
  await settle()
  if (mac) mayRead([resolve(program, '..', '..', '..')])
  const mark = () => statSync(program).size

  if (steps) {
    await publishLast()
    offered = 'last'
  }
  // A new computer needs up to a minute for its first look at a window. No made-up server answers meanwhile, and an app
  // that is open by then never gets signed in.
  await until('the first look at a window', () => (windowOf(process.pid), true), { limit: 240_000 })
  await openOlder(program)
  await wait(6_000)
  picture(`${SHOT}-1-open`)
  await begin('say hello from before')
  await until('its answer', () => answers(was.data) === 1, { limit: 40_000 })
  proven(`${OLD}, as it was released, works, and has a session`)
  picture(`${SHOT}-2-session`)

  if (steps) {
    await until(`the update to ${LAST}`, () => existsSync(join(was.updates, 'release.json')), { limit: 240_000 })
    if (asked.some((path) => path.includes(FIRST))) throw new Error('It saw the next app')
    await wait(4_000)
    picture(`${SHOT}-2-to-the-last`)
    // It reads what the version before it wrote, as soon as it starts. Both are of one team, which made-up ones lack.
    if (mac) mayRead([resolve(program, '..', '..', '..'), join(tmpdir(), 'last', 'Nexus.app')])
    // It had the next app in its feed all along. The last version, which starts now, gets it below.
    offered = 'gone'
    press(older.pid, 66, 65)
    await until('its end', () => older.exitCode !== null || older.signalCode !== null, { limit: 60_000 })
    await until(`${LAST} in its place`, () => existsSync(program) && readFileSync(program).includes(LAST), { limit: 120_000 })
    await wait(10_000)
    picture(`${SHOT}-2-the-last`)
    // It was started by the update. It goes on below, on the Mac as it is, elsewhere pointed to this computer first.
    if (windows) execFileSync('taskkill', ['/F', '/IM', `${PROGRAM}.exe`], { stdio: 'ignore' })
    else execFileSync('pkill', ['-9', '-f', program])
    await wait(2_000)
    if (!mac) redirect(program, key)
    else mayRead([resolve(program, '..', '..', '..')])
    if (rowsIn(was.data, USERS).length !== 1) throw new Error('The session is gone')
    proven(`${OLD} became ${LAST}, and never asked for the app after it`)
  } else await endOlder()
  // From here on it is the last version of today's app.
  const now = mark()
  const stayed = () => older.exitCode === null && mark() === now && !existsSync(join(was.updates, 'release.json'))
  ofLast = {}

  const wrong = Object.keys(NEXTS).filter((what) => what !== 'good')
  for (const [index, what] of wrong.entries()) {
    offered = what
    ;[fetched, asks, feeds, said] = [0, 0, 0, '']
    await openOlder(program)
    await until('its look at the feed', () => feeds > 0, { limit: 60_000 })
    const unread = NEXTS[what].minimumSystem !== NEXTS.good.minimumSystem
    if (!unread) await until('its download', () => fetched > 0, { limit: 90_000 })
    await wait(8_000)
    if (!stayed()) throw new Error(`It did not stay as it was: ${what}`)
    if (unread && asks) throw new Error(`It asked for a file that is ${what}`)
    if (what.startsWith('too new')) {
      settings(older.pid)
      await wait(3_000)
    }
    picture(`${SHOT}-3-${index}-${what.split(' ')[0]}`)
    proven(`An app that is ${what} is not ${unread ? 'even asked for' : 'taken'}. The older one stays, and works on.`)
    await endOlder()
  }

  offered = 'good'
  trouble = 'cut and gone'
  ;[asks, feeds] = [0, 0]
  await openOlder(program)
  await until('the next look at the feed', () => troubles.length === 1 && feeds > 1, { limit: 240_000 })
  await wait(5_000)
  if (!stayed() || asks !== 1) throw new Error(`It did not stay as it was after the offer was taken away: asked ${asks} times`)
  picture(`${SHOT}-3-gone`)
  proven('An offer that is taken away in the middle of the download leaves the older one as it is')
  await endOlder()
  const { id: projectId, scope } = rowsIn(was.data, 'select p.id, t.scope from projects p join threads t on t.project_id = p.id')[0]
  const day = 86_400_000
  const schedule = { id: 'sch_trial', projectId, title: 'Every morning', prompt: 'Look at the shop', agent: 'claude', permissionMode: 'acceptEdits', via: 'subscription', worktree: false, when: { kind: 'interval', minutes: 1_440 }, enabled: true, maxRunsPerDay: 12, catchUp: true, createdAt: Date.now(), anchor: Date.now(), nextRunAt: Date.now() + day, day: Math.floor(Date.now() / day), runsOnDay: 0, webhook: false, runs: [], active: [] }
  const store = new DatabaseSync(join(was.data, 'workbench.sqlite3'))
  store.prepare('insert into schedules (id, scope, project_id, body, token) values (?, ?, ?, ?, null)').run(schedule.id, scope, projectId, JSON.stringify(schedule))
  store.close()

  offered = 'good'
  trouble = env.SWITCH_SLOW ? 'slow' : 'cut'
  asks = 0
  troubles.length = 0
  await openOlder(program)
  await until('the update', () => existsSync(join(was.updates, 'release.json')), { limit: env.SWITCH_SLOW ? 900_000 : 240_000 })
  if (troubles.length !== 1 || asks !== 2 || older.exitCode !== null || mark() !== now) throw new Error(`After a download that was ${troubles}, asked for ${asks} times: it did not go on as it was`)
  proven(`A download that was ${troubles[0]} is asked for again by itself, and the app works on`)
  await wait(4_000)
  // It must still be at work when the older app stops it, which is after the new one is in its place. The hand is slow on
  // Windows, and putting it there took 40 seconds on an Intel Mac.
  const working = `take ${windows || mac ? 150 : 45} seconds`
  await begin(working, LAST)
  await until('the agent at work', () => rowsIn(was.data, "select 1 from threads where status = 'running'").length === 1, { limit: 30_000 })
  await wait(1_000)
  type(older.pid, 'and then this')
  await wait(500)
  pressKey(older.pid, 'Return')
  await until('the message that waits', () => rowsIn(was.data, USERS).some(({ text }) => text === 'and then this'), { limit: 15_000 })
  say(`an agent works, and a message waits (${JSON.stringify(rowsIn(was.data, "select name from sqlite_master where name = 'queued_turns'").length ? rowsIn(was.data, 'select * from queued_turns') : 'no list')})`)
  picture(`${SHOT}-4-ready`)
  const before = rowsIn(was.data, USERS)

  if (mac) mayRead([resolve(program, '..', '..', '..'), ...readdirSync('switched/apps').map((name) => resolve('switched/apps', name, 'Nexus.app'))])
  if (mac) say(`who may read: ${access()}`)
  press(older.pid, 66, 65)
  await wait(2_500)
  picture(`${SHOT}-5-asks`)
  if (older.exitCode !== null) throw new Error('It restarted without a question, with an agent at work')
  proven('With an agent at work it asks first')
  pressKey(older.pid, 'Tab')
  pressKey(older.pid, 'Tab')
  pressKey(older.pid, 'Return')
  await until(`the start of ${FIRST}`, () => starts(FIRST) === 1, { limit: 120_000 })
  await until('the older app’s end', () => older.exitCode !== null || older.signalCode !== null, { limit: 20_000 })
  proven(`${LAST} became ${FIRST} and started it by itself`)
  await until('its engine', () => existsSync(join(is.data, 'workbench.sqlite3')) && rowsIn(is.data, 'select 1 from schedules').length === 1, { limit: 60_000 })
  await wait(5_000)
  picture(`${SHOT}-6-new`)
  if (starts(FIRST) !== 1) throw new Error('It started more than once')
  await endThis()

  await openThis(program, FIRST)
  proven('Still signed in, without a question')
  const { prefs, channels } = await ask(page, 'app.desktop.state')
  if (prefs.updates.channel !== CHANNEL || channels.length !== 2) throw new Error(`Its updates: ${JSON.stringify({ updates: prefs.updates, channels })}`)
  proven(`It is on ${CHANNEL}, as before, and can change that`)
  const rows = await sessions()
  for (const title of new Set(before.map((row) => row.title))) if (!rows.some((row) => row.title === title)) throw new Error(`The session "${title}" is not there: ${JSON.stringify(rows)}`)
  await app.until('every word that was said', () => {
    const now = rowsIn(is.data, USERS).map(({ text }) => text)
    return before.every(({ text }) => now.includes(text))
  })
  const [plan] = rowsIn(is.data, 'select body from schedules').map(({ body }) => JSON.parse(body))
  if (plan.title !== schedule.title || !plan.enabled || plan.nextRunAt !== schedule.nextRunAt) throw new Error(`The schedule changed: ${JSON.stringify(plan)}`)
  proven(`Every session (${rows.length}) and the schedule are there, and every message`)
  const turns = () => rowsIn(is.data, `select e.seq, json_extract(e.body, '$.kind') as kind, json_extract(e.body, '$.text') as text from events e join threads t on t.id = e.thread_id where t.title = '${working}' order by e.seq`)
  if (turns().some(({ text }) => text === 'All done.')) throw new Error(`Its agent was done before the restart, so nothing was stopped: ${JSON.stringify(turns())}`)
  // What the card "Continue your agents" of the first start does (the picture -6-new shows it).
  const stopped = rows.find((row) => row.title === working)
  if (!stopped || stopped.busy) throw new Error(`The agent that was stopped: ${JSON.stringify(stopped)}`)
  await page.getByText(working, { exact: true }).first().click()
  await page.locator('main textarea[data-composer]:not([inert] *)').fill('Continue')
  await page.keyboard.press('Enter')
  // It gets its first message once more, so it takes its whole time again.
  await app
    .until('the agent and the message that waited', async () => turns().filter(({ text }) => text === 'All done.').length >= 2 && !(await sessions()).some(({ busy }) => busy), 400_000)
    .catch(async (error) => Promise.reject(new Error(`${error.message} ${JSON.stringify(turns())} ${JSON.stringify(rowsIn(is.data, 'select * from queued_turns'))} ${JSON.stringify((await sessions()).map(({ title, busy, state }) => ({ title, busy, state })))}`)))
  proven('The agent goes on when the person says so, and the message that waited reached it')
  await page.screenshot({ path: join(pictures, `${SHOT}-7-again.png`) })

  offered = 'next'
  await ask(page, 'app.desktop.setPrefs', { updates: { automatic: false } })
  await ask(page, 'app.desktop.checkForUpdates')
  let last
  await app
    .until('the next update', async () => ['ready', 'error'].includes((last = (await ask(page, 'app.desktop.state')).update).phase), 180_000)
    .catch((error) => Promise.reject(new Error(`${error.message} It says ${JSON.stringify(last)}`)))
  if (last.phase !== 'ready' || last.version !== NEXT) throw new Error(`It says ${JSON.stringify(last)}`)
  if (mac) mayRead([resolve('switched/apps', NEXT, 'Nexus.app')])
  void ask(page, 'app.desktop.restartToUpdate').catch(() => {})
  await until(`the start of ${NEXT}`, () => starts(NEXT) === 1, { limit: 180_000 })
  await wait(5_000)
  picture(`${SHOT}-8-next`)
  await endThis()
  await openThis(program, NEXT)
  if ((await sessions()).length !== rows.length) throw new Error('A session is gone')
  await wait(2_000)
  picture(`${SHOT}-9-name`)
  const names = await namesSeen({ pid: app.app.pid, program, version: NEXT, shows: () => picture(`${SHOT}-9-about`) })
  say(`its name: ${JSON.stringify(names)}`)
  const others = Object.entries(names).filter(([, name]) => !/^(.+ · )?Nexus$/.test(name ?? '') || /electron/i.test(name))
  if (others.length) throw new Error(`It is not called Nexus everywhere: ${JSON.stringify(names)}`)
  proven('It is called Nexus wherever the system names it')
  proven(`${FIRST} updated itself to ${NEXT}, in the same place, and nothing was lost`)
} catch (error) {
  process.exitCode = 1
  picture(`${SHOT}-fault`)
  const tail = (path) => (existsSync(path) ? readFileSync(path, 'utf8').slice(-4_000) : 'none')
  console.log(`✗ ${error.stack}\n\nThe older app said:\n${said.slice(-3_000)}\n\nThis app said:\n${app?.said().slice(-3_000)}\n\nIts log:\n${logged().slice(-4_000)}\n\nIts engine's log:\n${tail(join(is.data, 'service.log'))}\n\nAsked for:\n${asked.slice(-40).join('\n')}\n\nWho asks:\n${whoAsks()}\n\nThe keychain:\n${access()}`)
}
app?.app.kill('SIGKILL')
older?.kill('SIGKILL')
// One that the update started is not ours to end by its handle, and its question would cover the next check.
if (mac) spawnSync('pkill', ['-9', '-f', join(home, 'Applications', 'Nexus.app')])
await wait(2_000)
// Its engine works on without it, as it should. The next check starts with none.
try {
  process.kill(JSON.parse(readFileSync(join(is.data, 'run', 'engine.json'), 'utf8')).pid)
} catch {
  // There is none.
}
await wait(1_000)
drop()
process.exit()
