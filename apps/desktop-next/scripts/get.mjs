// `npm run get`: the engine (nexus-host) and the made-up server for this computer, so that nobody needs Rust to work on
// the app. GitHub builds both once for each commit of the engine (.github/workflows/desktop-next-engine.yml). GitHub gives
// them to anybody who is signed in, so they come through the person's own `gh` sign-in.
// It runs before `npm ci` too (`npm run try`), so it imports only Node.
//
//   npm run get              gets what is missing, or was built for another commit
//   npm run get -- --again   also replaces what you built yourself
//   node scripts/get.mjs --before fake|engine    what `npm run dev` and the others run first: silent when all is there
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const REPO = 'nexus-xyz/nexus'
const here = dirname(dirname(fileURLToPath(import.meta.url)))
const exe = process.platform === 'win32' ? '.exe' : ''
/** Windows on an ARM chip runs programs for x64 by itself. */
const SYSTEMS = { 'darwin-arm64': 'mac-arm64', 'darwin-x64': 'mac-x64', 'win32-x64': 'windows-x64', 'win32-arm64': 'windows-x64', 'linux-x64': 'linux-x64' }
const PARTS = {
  engine: { name: `nexus-host${exe}`, folder: ['resources', 'bin'], env: 'NEXUS_HOST_BINARY' },
  fake: { name: `serve${exe}`, folder: ['.fake'], env: 'NEXUS_FAKE_SERVE' },
}

/** The commit of the engine that this app is made for. */
export function commitOf(root = here) {
  const [commit] = /[0-9a-f]{40}/.exec(readFileSync(join(root, 'src', 'shared', 'nexus-kit', 'README.md'), 'utf8')) ?? []
  if (!commit) throw new Error('src/shared/nexus-kit/README.md names no commit of the engine.')
  return commit
}

const fileOf = (part, root) => join(root, ...PARTS[part].folder, PARTS[part].name)
/** Beside a file that was fetched: what it was built from. A file without it was built here by somebody. */
const markOf = (part, root) => `${fileOf(part, root)}.version`

/** `own`: built by the person, or named in the environment. `old`: fetched, for another commit. */
export function stateOf(part, root = here) {
  if (process.env[PARTS[part].env]) return 'own'
  const mark = markOf(part, root)
  if (existsSync(fileOf(part, root))) return !existsSync(mark) ? 'own' : readFileSync(mark, 'utf8').trim() === commitOf(root) ? 'right' : 'old'
  // Where `npm run fake:build` also leaves it (dev/fake/server.ts).
  if (part === 'fake' && existsSync(join(process.env.CARGO_TARGET_DIR ?? join(process.env.NEXUS_REPO ?? join(root, '..', '..'), 'target'), 'debug', 'examples', PARTS.fake.name))) return 'own'
  return 'none'
}

class Missing extends Error {}

const INSTALL = { darwin: 'brew install gh', win32: 'winget install --id GitHub.cli' }[process.platform] ?? 'https://github.com/cli/cli/blob/trunk/docs/install_linux.md'

/** What GitHub's own program says, in words that say what to do. */
export function why({ code, status, said = '' }) {
  if (code === 'ENOENT') return `GitHub's program \`gh\` is not installed. Get it (${INSTALL}), then run \`gh auth login\`.`
  if (code === 'ETIMEDOUT') return 'GitHub took too long to answer. Try again.'
  if (status === 4 || /gh auth login|HTTP 401/.test(said)) return 'You are not signed in to GitHub here. Run `gh auth login`.'
  if (/SAML|SSO/.test(said)) return 'GitHub wants you to sign in with your company once more. Run `gh auth refresh`.'
  if (/rate limit/i.test(said)) return 'GitHub says that you asked too often. Try again in some minutes.'
  if (/HTTP 40[34]/.test(said)) return `GitHub does not let this account fetch from ${REPO}. \`gh auth status\` says which account it is, and \`gh auth switch\` changes to another one.`
  if (/error connecting|dial tcp|no such host|timeout/i.test(said)) return 'GitHub cannot be reached. Are you online?'
  return `GitHub's program said: ${said.trim().split('\n')[0] || `it ended with ${status}`}`
}

function gh(words, timeout) {
  const { error, status, stdout, stderr } = spawnSync('gh', words, { encoding: 'utf8', timeout, maxBuffer: 1e8, env: { ...process.env, GH_PROMPT_DISABLED: '1', GH_HOST: 'github.com', NO_COLOR: '1' } })
  if (error || status !== 0) throw new Missing(why({ code: error?.code, status, said: stderr }))
  return stdout
}

/**
 * Only what this repository's own workflows built, on main or on the branch that is open here: its code runs anyway.
 */
export function pick(artifacts, branch) {
  return artifacts
    .filter(({ expired, workflow_run: run }) => !expired && run && run.head_repository_id === run.repository_id && (run.head_branch === 'main' || run.head_branch === branch))
    .sort((a, b) => b.id - a.id)[0]
}

function branchOf(root) {
  if (process.env.GITHUB_ACTIONS) return process.env.GITHUB_HEAD_REF || process.env.GITHUB_REF_NAME
  return spawnSync('git', ['rev-parse', '--abbrev-ref', 'HEAD'], { cwd: root, encoding: 'utf8' }).stdout?.trim() || undefined
}

const sha256 = (file) => createHash('sha256').update(readFileSync(file)).digest('hex')

/** Each file must be the one that SHA256SUMS names. */
export function checkSums(folder, names) {
  const sums = new Map(readFileSync(join(folder, 'SHA256SUMS'), 'utf8').split('\n').flatMap((line) => (/^[0-9a-f]{64} [ *]/.test(line) ? [[line.slice(66).trim(), line.slice(0, 64)]] : [])))
  for (const name of names) if (!sums.has(name) || sums.get(name) !== sha256(join(folder, name))) throw new Missing(`${name} did not arrive as it was built. Try again.`)
}

/** Fetches what is missing. `{ got }` names the parts it put in place. `{ problem }` says in plain words why it could not. */
export function get({ root = here, again = false, say = () => {} } = {}) {
  const wanted = Object.keys(PARTS).filter((part) => !process.env[PARTS[part].env] && (again || !['own', 'right'].includes(stateOf(part, root))))
  if (wanted.length === 0) return { got: [] }
  const base = join(root, '.fake')
  let folder
  try {
    const system = SYSTEMS[`${process.platform}-${process.arch}`]
    if (!system) throw new Missing(`GitHub builds nothing for ${process.platform} on ${process.arch}. Build it here: docs/START.md.`)
    const commit = commitOf(root)
    const name = `desktop-next-parts-${system}-${commit}`
    const found = pick(JSON.parse(gh(['api', `repos/${REPO}/actions/artifacts?name=${name}&per_page=100`], 30_000)).artifacts, branchOf(root))
    if (!found) throw new Missing(`GitHub has not built the engine ${commit.slice(0, 8)} for ${system} yet. It does so after a merge to main, in about 20 minutes. Or build it here (docs/START.md): https://github.com/${REPO}/actions/workflows/desktop-next-build.yml`)
    say(`Getting the engine and the made-up server for this computer (${Math.round(found.size_in_bytes / 1e6)} MB)…`)
    mkdirSync(base, { recursive: true })
    // What a program that still ran could not remove last time.
    for (const left of readdirSync(base)) if (left.startsWith('get-')) tryRemove(join(base, left))
    folder = mkdtempSync(join(base, 'get-'))
    gh(['run', 'download', String(found.workflow_run.id), '--repo', REPO, '--name', name, '--dir', folder], 600_000)
    checkSums(folder, wanted.map((part) => PARTS[part].name))
    for (const part of wanted) {
      const file = fileOf(part, root)
      const fresh = join(folder, PARTS[part].name)
      chmodSync(fresh, 0o755)
      mkdirSync(dirname(file), { recursive: true })
      // Windows moves a program that runs, but does not write over it.
      if (existsSync(file)) renameSync(file, join(folder, `${PARTS[part].name}.before`))
      renameSync(fresh, file)
      writeFileSync(markOf(part, root), commit)
    }
    return { got: wanted }
  } catch (error) {
    return { got: [], problem: error instanceof Missing ? error.message : `It could not be put in place: ${error.message}` }
  } finally {
    if (folder) tryRemove(folder)
  }
}

function tryRemove(path) {
  try {
    rmSync(path, { recursive: true, force: true })
  } catch {
    // A program in it still runs. The next time removes it.
  }
}

const NAMES = { engine: 'Engine', fake: 'Made-up server' }

function main(args) {
  const say = (mark, text) => console.log(`${mark} ${text}`)
  const before = args.includes('--before') ? args[args.indexOf('--before') + 1] : undefined
  if (before && ['own', 'right'].includes(stateOf(before))) return 0
  const { problem } = get({ again: args.includes('--again'), say: (text) => say('·', text) })
  if (problem) say('!', problem)
  let good = true
  for (const part of before ? [before] : Object.keys(PARTS)) {
    const state = stateOf(part)
    if (state === 'right') say('✓', `${NAMES[part]}: the right one is here`)
    else if (state === 'own') say('✓', `${NAMES[part]}: the one you built or named yourself`)
    else if (state === 'old') say('!', `${NAMES[part]}: still the one from before. Most things work with it.`)
    else if (part === 'engine') say('!', 'Engine: none here. The app then uses the one inside an installed Nexus on a Mac or on Windows, or opens without sessions on this computer.')
    else say('✗', 'Made-up server: none here, and this needs it.')
    if (state === 'none') good = false
  }
  // Without an engine the app still opens.
  return good || before === 'engine' ? 0 : 1
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = main(process.argv.slice(2))
