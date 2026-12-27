// How often does a Mac ask the person something because of this app, that they did not start themselves? Two questions
// count. The one for the keychain's password: securityd's own words in the system log say each. And the one for Documents
// and such folders: GitHub's Macs have the system's protection off and never ask it, so what counts here is each time that
// the app's own process reads inside such a folder. The engine's reads are counted beside it.
// For .github/workflows/desktop-next-prompts.yml, on a throwaway keychain.
//
//   node scripts/prompts.mjs <build A.app> <build B.app> <release C.app> <release D.app>
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { copyFileSync, mkdirSync, readdirSync, readlinkSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright-core'
import { ask, engine, until } from './packed.mjs'

if (process.env.CI !== 'true' || process.platform !== 'darwin') throw new Error('Only on a Mac of GitHub.')
const [A, B, C, D] = process.argv.slice(2)
const home = homedir()
const support = join(home, 'Library', 'Application Support')
const SERVER = 'http://127.0.0.1:47831'
const PASSWORD = process.env.TRIAL_KEYCHAIN_PASSWORD
const KEYCHAIN = 'trial.keychain-db'
const run = (program, ...words) => spawnSync(program, words, { encoding: 'utf8' })
const say = (what) => console.log(`  ${what}`)
mkdirSync('prompts', { recursive: true })

const me = { tenant: { id: 't_trial', slug: 'trial', name: 'Trial' }, user: { id: 'u_trial', name: 'Trial', email: 'trial@example.com' } }
const ANSWERS = { '/v1/tenants/me': me, '/v1/auth/whoami': me, '/v1/orgs/settings': { agentSubscriptions: true }, '/v1/agents/sessions': { id: 'ags_trial' } }
const KEY = 'nexus-trial-key'
createServer((request, response) => {
  const answer = request.headers.authorization === `Bearer ${KEY}` && ANSWERS[new URL(request.url, 'http://x').pathname]
  response.writeHead(answer ? 200 : 404, { 'content-type': 'application/json' })
  response.end(JSON.stringify(answer || { error: { message: 'not here' } }))
}).listen(47831, '127.0.0.1')

const stamp = () => new Date().toLocaleString('sv')
const raw = (since, name) => {
  const { stdout } = run('log', 'show', '--start', since, '--info', '--debug', '--style', 'compact', '--predicate', '(process == "securityd" AND subsystem == "com.apple.securityd" AND NOT eventMessage CONTAINS "Apple-signed") OR (process == "tccd" AND eventMessage CONTAINS "AUTHREQ_PROMPTING") OR process == "SecurityAgent"')
  writeFileSync(join('prompts', `${name}.log`), stdout)
  return stdout.split('\n')
}
const picture = (name) => run('screencapture', '-x', join('prompts', `${name}.png`))
const script = (words) => run('osascript', '-e', `tell application "System Events" to tell process "SecurityAgent" to ${words}`)
const signs = (path) => /^CDHash=(\w+)$/m.exec(run('codesign', '-dvvv', path).stderr)?.[1].slice(0, 8)
for (const app of [A, B, C, D]) say(`${app}: app ${signs(app)}, helper ${signs(join(app, 'Contents/Frameworks/Nexus (Electron) Helper.app'))}, engine ${signs(join(app, 'Contents/Resources/bin/nexus-host'))}`)

const place = '/Applications/Nexus (Electron).app'
/** As a person quits it. Its engine goes too: the next build brings its own. */
async function ends() {
  try {
    const pid = Number(readlinkSync(join(support, 'Nexus Electron', 'SingletonLock')).split('-').at(-1))
    process.kill(pid, 'SIGTERM')
    for (let tries = 0; tries < 24 && run('kill', '-0', String(pid)).status === 0; tries++) await wait(500)
    run('kill', '-9', String(pid))
  } catch {}
  run('pkill', '-f', 'nexus-host')
}
const counted = []
let wrong = false
/** Reads inside them. That the folders are there is looked up at each start of any app. */
const INSIDE = new RegExp(`${home}/(Documents|Desktop|Downloads|Library/(Containers|Group Containers|Mobile Documents))/`)
function install(app) {
  rmSync(place, { recursive: true, force: true })
  execFileSync('ditto', [app, place])
}
let port = 9300
/** `keys`: whose question about which item is right. `folders`: whether the person did something that reads in one. */
async function look(name, work, { answer = 'Deny', keys = [], folders = false } = {}) {
  const since = stamp()
  const watched = join('prompts', `${name}.files`)
  const watcher = spawn('bash', ['-c', `sudo fs_usage -w -f pathname 2>&1 | grep --line-buffered -E '${INSIDE.source}' > '${watched}'`], { detached: true, stdio: 'ignore' })
  await wait(1_500)
  port++
  const started = run('open', '-n', '-a', place, '--args', `--remote-debugging-port=${port}`)
  if (started.status) say(started.stderr)
  let asked = 0
  let page
  let over
  let done = false
  const opening = (async () => {
    const browser = await until('a page', () => chromium.connectOverCDP(`http://127.0.0.1:${port}`), { limit: 40_000 })
    page = await until('a page', () => browser.contexts()[0].pages().find((one) => one.url().startsWith('app://')), { limit: 15_000 })
    say(`${name}: it opened, after ${asked} questions`)
    await work(page)
    done = true
    say(`${name}: ${JSON.stringify((await ask(page, 'host.state')).auth.status)}`)
  })().catch(async (error) => say(`${name}: ${error.message.split('\n')[0]} ${page && JSON.stringify(await ask(page, 'host.state').catch(() => 'no state')).slice(0, 900)}`)).finally(() => (over = Date.now()))
  for (let quiet = Date.now(), end = quiet + 70_000; Date.now() < end && (!over || Date.now() - Math.max(quiet, over) < 8_000); await wait(700)) {
    if (!run('pgrep', '-x', 'SecurityAgent').stdout.trim()) continue
    // It goes a moment after its question does.
    if (script('get name of button 1 of window 1').status && script('get static texts of window 1').status) continue
    const seen = script('get value of static texts of window 1')
    const buttons = script('get name of buttons of window 1')
    asked++
    picture(`${name}-${asked}`)
    say(`${name} question ${asked}: ${seen.stdout.trim()}${seen.stderr.trim()} [${buttons.stdout.trim()}]`)
    if (answer !== 'Deny') script(`set value of text field 1 of window 1 to "${PASSWORD}"`)
    const pressed = script(`click button "${answer}" of window 1`)
    if (pressed.status) {
      say(`   ${pressed.stderr.trim()}`)
      run('sudo', 'killall', '-9', 'SecurityAgent')
    }
    quiet = Date.now()
    await wait(1_500)
  }
  // A page whose host waits for an answer of the system never answers.
  if (!over && !(await Promise.race([opening.then(() => true), wait(5_000)]))) say(`${name}: its page did not answer`)
  picture(`${name}-end`)
  await ends()
  await wait(2_000)
  run('sudo', 'pkill', '-INT', '-x', 'fs_usage')
  await wait(500)
  watcher.unref()
  const reads = readFileSync(watched, 'utf8').split('\n').filter((line) => !/ (lstat64|getattrlist|readlink) /.test(line))
  const own = reads.filter((line) => /\s(Nexus \(Electron\).*|.*Electron\) Helper)\.\d+\s*$/.test(line)).length
  const engines = reads.filter((line) => /\s(nexus-host|git)\.\d+\s*$/.test(line)).length
  const lines = raw(since, name)
  const questions = lines.filter((line) => line.includes('displaying keychain prompt')).map((line) => `${/Nexus \(Electron\) Helper/.test(line.split('; ACL')[0]) ? 'helper' : /nexus-host/.test(line.split('; ACL')[0]) ? 'engine' : 'app'}: ${/desc:([^)]*)/.exec(line)?.[1]}`)
  const prompted = lines.filter((line) => line.includes('AUTHREQ_PROMPTING'))
  const right = done && JSON.stringify(questions) === JSON.stringify(keys) && own > 0 === folders && !prompted.length
  wrong ||= !right
  counted.push(`${right ? 'right' : 'WRONG'}  ${name}: ${questions.length} keychain [${questions.join(' | ')}], ${own} reads in the person's folders (and ${engines} of the engine)${done ? '' : ', and it did not get to the end'}`)
  say(counted.at(-1))
}

const ID = 'xyz.nexus.desktop-electron'
const ours = [ID, `${ID}.engine`, 'Nexus Electron Safe Storage', 'Nexus Electron Release Safe Storage']
const theirs = join(support, 'xyz.nexus.desktop')
/** As on a computer that never had this app. The installed one stays. */
function clean() {
  for (const folder of [ID, `${ID}.engine`, 'Nexus Electron']) rmSync(join(support, folder), { recursive: true, force: true })
  for (const service of ours) while (run('security', 'delete-generic-password', '-s', service, KEYCHAIN).status === 0);
  mkdirSync(join(support, ID), { recursive: true })
  writeFileSync(join(support, ID, 'settings.json'), JSON.stringify({ gatewayUrl: SERVER }))
}
/**
 * To a Mac's keychain, every version of one Apple team is one app. A made-up certificate has no team, so this says of the
 * next version what the system would know by itself.
 */
function sameTeam(app) {
  const inside = join(app, 'Contents', 'Frameworks')
  const programs = [app, join(app, 'Contents/Resources/bin/nexus-host'), ...readdirSync(inside).filter((name) => name.endsWith('.app')).map((name) => join(inside, name))]
  const hashes = programs.map((path) => `cdhash:${/^CDHash=(\w+)$/m.exec(run('codesign', '-dvvv', path).stderr)[1]}`).join(',')
  for (const service of ours) run('security', 'set-generic-password-partition-list', '-s', service, '-S', hashes, '-k', PASSWORD, KEYCHAIN)
}
const ready = (page) => until('its engine', async () => (await ask(page, 'host.state')).local.state === 'ready', { limit: 30_000 })
const signIn = async (page) => {
  await ask(page, 'app.desktop.setPrefs', { updates: { automatic: false }, keepAgents: false, onboarding: 'done' })
  await ask(page, 'auth.useKey', { key: KEY })
  await ready(page)
}
const addServer = (page) => engine(page, 'changeMcpServer', { change: { kind: 'add', server: { name: 'made', runs: { kind: 'command', command: '/usr/bin/true', args: [] }, secrets: [{ name: 'A_KEY', value: 'secret' }] } }, idempotencyKey: randomUUID() })
const servers = async (page) => {
  await ready(page)
  for (const time of [1, 2]) say(`   servers ${time}: ${JSON.stringify(await engine(page, 'listMcpServers', {}).catch((error) => error.message.slice(0, 160))).slice(0, 200)}`)
}

const project = join(home, 'Documents', 'shop')
mkdirSync(project, { recursive: true })
const git = (...words) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...words], { cwd: project, stdio: 'ignore' })
git('init', '-b', 'main')
git('commit', '--allow-empty', '-m', 'First')
git('update-ref', 'refs/nexus/checkpoints/old/1', 'HEAD')

// The installed Nexus app: its items in the keychain, and a session in a project in Documents. Its store has the shape
// that an engine makes.
clean()
install(A)
await look('0-no-other-app', signIn)
for (const service of ['xyz.nexus.desktop', 'xyz.nexus.desktop-gpui']) run('security', 'add-generic-password', '-s', service, '-a', SERVER, '-w', 'theirs', KEYCHAIN)
mkdirSync(theirs, { recursive: true })
for (const file of readdirSync(join(support, `${ID}.engine`)).filter((name) => name.startsWith('workbench.sqlite3'))) copyFileSync(join(support, `${ID}.engine`, file), join(theirs, file))
const db = new DatabaseSync(join(theirs, 'workbench.sqlite3'))
const row = (table, values) => db.prepare(`insert into ${table} (${Object.keys(values).join(', ')}) values (${Object.keys(values).map(() => '?').join(', ')})`).run(...Object.values(values))
row('projects', { id: 'p', name: 'Shop', path: project, added_at: 1 })
row('threads', { id: 'old', project_id: 'p', scope: `${SERVER}|trial`, title: 'An old one', agent: 'claude', permission_mode: 'default', via: 'subscription', status: 'idle', native_id: 'n', native_started: 1, created_at: Date.now(), updated_at: Date.now() })
db.close()

const KEY_OF_APP = 'app: Nexus Electron Safe Storage'
const KEY_OF_ENGINE = `engine: ${ID}.engine`
clean()
await look('1-first', async (page) => (await signIn(page), addServer(page)))
await look('2-again', ready)
// A plan that a build with another signature kept.
const owner = createHash('sha256').update(`${SERVER}|u_trial`).digest('hex')
writeFileSync(join(support, ID, 'plans.json'), JSON.stringify({ owner, approvals: [{ id: 'made-1', agent: 'claude', kept: 'computer' }] }))
run('security', 'add-generic-password', '-s', ID, '-a', 'cloud-claude:made-1', '-w', 'sk-ant-oat01-madeupmadeupmadeupmadeup', KEYCHAIN)
install(B)
const signedOut = (page) => until('its sign-in', async () => (await ask(page, 'host.state')).auth.status === 'signed-out')
await look('3-next-build-deny', signedOut, { keys: [KEY_OF_APP] })
await look('4-next-build-allow', ready, { answer: 'Always Allow', keys: [KEY_OF_APP] })
await look('5-its-servers', servers, { answer: 'Always Allow', keys: [KEY_OF_ENGINE] })
await look('6-again', servers)
install(C)
await look('7-first-release', signIn)
await look('8-release-again', ready)
clean()
await look('9-release-first', async (page) => (await signIn(page), addServer(page)))
await look('10-release-again', servers)
install(D)
sameTeam(D)
await look('11-release-updated', servers)
// The person opens the old session, which works in Documents. This one is theirs, and it proves that such reads are seen.
await look('12-old-session', async (page) => {
  await ready(page)
  const ours = new DatabaseSync(join(support, `${ID}.engine`, 'workbench.sqlite3'), { readOnly: true })
  const { here } = ours.prepare("select here from electron_carried where id = 'old'").get()
  ours.close()
  await ask(page, 'local.opened', { session: here })
  await until('its saved point', () => git('rev-parse', '--verify', `refs/nexus/checkpoints/${here}/1`) !== undefined)
}, { folders: true })
console.log(`\n${counted.join('\n')}`)
process.exit(wrong ? 1 : 0)
