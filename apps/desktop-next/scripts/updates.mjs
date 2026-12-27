// Does a released app update itself, and only to what is ours? For a runner of CI, after scripts/trial/pack.mjs packed two
// versions with a made-up certificate. The older one is installed and used: someone signs in, one session has ended,
// and an agent works. It is offered every wrong update first and must stay as it is. Then the right one: it restarts as
// the new version, the same engine goes on under it, and sign-in, sessions and the agent are all there.
//
//   node scripts/updates.mjs <the older app: its installer, .AppImage or .app> <folder> [Electron's flags]
//
// In <folder>: `good` and `bad-<why>`, each with files and feeds as scripts/release/feed.mjs writes them. The apps look
// at http://127.0.0.1:47831. It installs a program and uses the real folders of whoever runs it, so only CI may.
import { execFileSync, spawnSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { chmodSync, copyFileSync, createReadStream, existsSync, mkdirSync, readdirSync, readFileSync, readlinkSync, statSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { homedir } from 'node:os'
import { basename, join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { ask, engine, madeFolders, startApp, until } from './packed.mjs'

if (process.env.CI !== 'true') throw new Error('Only on a computer of GitHub: it installs an app, and changes the real folders of the app.')
const PORT = 47831
const KEY = 'nexus-trial-key'
const { platform, env } = process
const [mac, windows] = [platform === 'darwin', platform === 'win32']
const [older, folder, ...flags] = process.argv.slice(2)
const deb = older.endsWith('.deb')

const home = homedir()
const support = join(home, 'Library', 'Application Support')
const ID = 'xyz.nexus.desktop-electron'
const config = mac ? join(support, ID) : windows ? join(env.APPDATA, ID) : join(home, '.config', ID)
const data = mac ? join(support, `${ID}.engine`) : windows ? join(env.LOCALAPPDATA, `${ID}.engine`) : join(home, '.local', 'share', ID)
const user = join(mac ? support : windows ? env.APPDATA : join(home, '.config'), 'Nexus Electron')

const say = (what) => console.log(`  ${what}`)
const versionOf = (name) => /^version: (\S+)$/m.exec(readFileSync(join(folder, name, readdirSync(join(folder, name)).find((file) => file.endsWith('.yml'))), 'utf8'))[1]
const NEW = versionOf('good')

// The feed, and as much of a Nexus server as tells whose key it is and that they may use their own plan.
const me = { tenant: { id: 't_trial', slug: 'trial', name: 'Trial' }, user: { id: 'u_trial', name: 'Trial', email: 'trial@example.com' } }
const ANSWERS = { '/v1/tenants/me': me, '/v1/auth/whoami': me, '/v1/orgs/settings': { agentSubscriptions: true }, '/v1/agents/sessions': { id: 'ags_trial' } }
let offered
const asked = []
createServer((request, response) => {
  const path = decodeURIComponent(new URL(request.url, 'http://x').pathname)
  asked.push(path)
  const answer = request.headers.authorization === `Bearer ${KEY}` && ANSWERS[path]
  if (answer) {
    response.writeHead(200, { 'content-type': 'application/json' })
    return response.end(JSON.stringify(answer))
  }
  const file = path.startsWith('/beta/') && offered && join(folder, offered, basename(path))
  if (!file || !existsSync(file)) {
    response.writeHead(404, { 'content-type': 'application/json' })
    return response.end('{"error":{"message":"not here"}}')
  }
  const { size } = statSync(file)
  // One range at a time, as the downloads server.
  const [, from, to] = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? '') ?? []
  const start = Number(from ?? 0)
  const end = to ? Math.min(Number(to), size - 1) : size - 1
  response.writeHead(from ? 206 : 200, { 'content-length': end - start + 1, 'accept-ranges': 'bytes', ...(from && { 'content-range': `bytes ${start}-${end}/${size}` }) })
  createReadStream(file, { start, end }).pipe(response)
}).listen(PORT, '127.0.0.1')

/** Puts the older app where a person has it, and says which program starts it. */
function install() {
  if (deb) {
    execFileSync('sudo', ['apt-get', 'install', '-yq', older], { stdio: 'inherit' })
    return '/opt/Nexus (Electron)/nexus-desktop-electron'
  }
  if (windows) {
    execFileSync(older, ['/S'], { stdio: 'inherit' })
    return join(env.LOCALAPPDATA, 'Programs', 'nexus-desktop-electron', 'Nexus (Electron).exe')
  }
  const apps = join(home, mac ? 'Applications' : 'my apps')
  mkdirSync(apps, { recursive: true })
  if (mac) {
    execFileSync('ditto', [older, join(apps, 'Nexus (Electron).app')])
    return join(apps, 'Nexus (Electron).app', 'Contents', 'MacOS', 'Nexus (Electron)')
  }
  copyFileSync(older, join(apps, basename(older)))
  chmodSync(join(apps, basename(older)), 0o755)
  return join(apps, basename(older))
}
/** An AppImage with its version in its name gets the new name. */
const installed = (program) => (deb || mac || windows ? program : join(program, '..', readdirSync(join(program, '..')).find((name) => name.endsWith('.AppImage'))))

const running = (pid) => {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}
const enginePid = () => JSON.parse(readFileSync(join(data, 'run', 'engine.json'), 'utf8')).pid
const starts = (version) => {
  try {
    return readFileSync(join(user, 'logs', 'desktop.log'), 'utf8').split(`started ${version} on`).length - 1
  } catch {
    return 0
  }
}
/** Ends the app that the update started, as a crash would: nobody can press Quit in it. Its engine is not asked. */
async function endApp() {
  if (windows) execFileSync('taskkill', ['/F', '/IM', 'Nexus (Electron).exe'], { stdio: 'ignore' })
  else {
    const pid = Number(readlinkSync(join(user, 'SingletonLock')).split('-').at(-1))
    process.kill(pid, 'SIGKILL')
    await until('the end of the app', () => !running(pid), { limit: 10_000 })
  }
  await wait(3_000)
}
/**
 * A Mac's keychain knows an app by its Apple team. A made-up certificate has none, so there each version counts as another
 * app, and the system asks the person before it gives the sign-in away. This says yes in their place.
 */
function sameMaker(app) {
  const programs = [app, ...readdirSync(join(app, 'Contents', 'Frameworks')).filter((name) => name.endsWith('.app')).map((name) => join(app, 'Contents', 'Frameworks', name))]
  const hashes = programs.map((path) => /^CDHash=(\w+)$/m.exec(spawnSync('codesign', ['--display', '--verbose=4', path], { encoding: 'utf8' }).stderr)[1])
  execFileSync('security', ['set-generic-password-partition-list', '-s', 'Nexus Electron Release Safe Storage', '-S', hashes.map((hash) => `cdhash:${hash}`).join(','), '-k', env.TRIAL_KEYCHAIN_PASSWORD, 'trial.keychain-db'], { stdio: 'ignore' })
}

const { bin, project, drop } = madeFolders()
mkdirSync(config, { recursive: true })
// The new version is started by the system or its installer, without what this check has in its environment.
writeFileSync(join(config, 'settings.json'), JSON.stringify({ gatewayUrl: `http://127.0.0.1:${PORT}` }))

let app
let page
const update = async () => (await ask(page, 'app.desktop.state')).update
const version = async () => (await ask(page, 'app.info')).version
const rows = async () => (await engine(page, 'listSessions', {})).rows
const told = async (session) => JSON.stringify((await engine(page, 'listSessionEvents', { session, after: 0, limit: 500 })).events.map(({ event }) => event))
const answered = async (session) => (await told(session)).includes('All done.')
/** Asks for updates, and waits for the end of it. */
async function check(what) {
  offered = what
  await ask(page, 'app.desktop.checkForUpdates')
  let last
  return app.until(`an answer about ${what}`, async () => (last = await update()) && !['idle', 'checking', 'downloading'].includes(last.phase) && last, 240_000).catch((error) => {
    throw new Error(`${error.message} It says ${JSON.stringify(last)}`)
  })
}
async function open(program) {
  app = await startApp(program, { bin, flags })
  page = await app.page()
  page.setDefaultTimeout(30_000)
}

try {
  const program = install()
  await open(program)
  const OLD = await version()
  say(`${OLD} is open`)
  await ask(page, 'app.desktop.setPrefs', { updates: { automatic: false }, keepAgents: true, onboarding: 'done' })
  // A machine that asks for a password to its keychain would leave this waiting.
  await Promise.race([ask(page, 'auth.useKey', { key: KEY }), wait(60_000).then(() => Promise.reject(new Error('the sign-in was not kept')))])
  await app.until('its engine', async () => (await ask(page, 'host.state')).local.state === 'ready')
  say('someone is signed in, and its engine is connected')

  if (deb) {
    const got = await check('good')
    if (got.phase !== 'available' || got.version !== NEW) throw new Error(`It says ${JSON.stringify(got)}`)
    await wait(3_000)
    if (asked.some((path) => path.endsWith('.deb'))) throw new Error('It fetched the file by itself.')
    await page.evaluate(() => globalThis.location.assign('#/settings?section=computer'))
    await page.getByRole('button', { name: 'Download' }).first().waitFor()
    await page.screenshot({ path: 'update.png' })
    console.log(`✓ A .deb hears of ${NEW} and offers its download. It fetches and installs nothing by itself.`)
  } else {
    const { project: made } = await engine(page, 'addProject', { folder: project, picked: true, idempotencyKey: randomUUID() })
    const start = async (text) => (await engine(page, 'createSession', { project: made.id, text, agent: 'claude', provider: 'subscription:claude:own', idempotencyKey: randomUUID() })).row.id
    const over = await start('long shift 1 of 3')
    await app.until('the first session', async () => (await answered(over)) && !(await rows()).find(({ id }) => id === over).busy).catch(async (error) => {
      throw new Error(`${error.message} ${(await told(over)).slice(-2_000)}`)
    })
    say('a session ran to its end')

    for (const wrong of readdirSync(folder).filter((name) => name.startsWith('bad-'))) {
      const got = await check(wrong)
      if (got.phase !== 'error' || !got.message.startsWith('The download was damaged or not signed by Nexus')) throw new Error(`${wrong}: it says ${JSON.stringify(got)}`)
      say(`refused: ${wrong.slice(4).replaceAll('-', ' ')}`)
    }

    const works = await start('take 200 seconds')
    await app.until('the agent at work', async () => (await rows()).some(({ id, busy }) => id === works && busy)).catch(async (error) => {
      throw new Error(`${error.message} ${(await told(works)).slice(-2_000)}`)
    })
    const got = await check('good')
    if (got.phase !== 'ready' || got.version !== NEW) throw new Error(`It says ${JSON.stringify(got)}`)
    if ((await version()) !== OLD) throw new Error('it changed before the restart')
    const pid = enginePid()
    await page.screenshot({ path: 'update.png' })
    say(`${NEW} is downloaded, and an agent works`)

    // The page goes away under this call.
    void ask(page, 'app.desktop.restartToUpdate').catch(() => {})
    await until(`the start of ${NEW}`, () => starts(NEW) === 1, { limit: 180_000 })
    say(`it started again by itself, as ${NEW}`)
    await wait(8_000)
    if (enginePid() !== pid || !running(pid)) throw new Error('the engine is another one')
    await endApp()

    offered = undefined
    let state
    const signedIn = async (limit) => {
      await open(installed(program))
      if ((await version()) !== NEW) throw new Error(`it is ${await version()}`)
      // A call that waits for the system's question never answers.
      const look = () => Promise.race([ask(page, 'host.state'), wait(2_000)])
      await app.until('the sign-in', async () => (state = await look())?.auth.status === 'signed-in' && state.local.state === 'ready', limit).catch((error) => {
        throw new Error(`${error.message} It says ${JSON.stringify(state)}`)
      })
    }
    if (mac) {
      await signedIn(20_000).catch(async (error) => {
        say(`the keychain does not know this version, as expected with a made-up certificate. Now it is told. (${error.message})`)
        await endApp()
        sameMaker(join(program, '..', '..', '..'))
        await signedIn(60_000)
      })
    } else await signedIn(60_000)
    const now = await rows()
    if (![over, works].every((id) => now.some((row) => row.id === id))) throw new Error('a session is gone')
    if (!now.find(({ id }) => id === works).busy) throw new Error('the agent was stopped')
    if (enginePid() !== pid || !running(pid)) throw new Error('the engine is another one')
    say('still signed in, both sessions are there, and the agent works on in the same engine')
    await app.until('the end of its work', async () => (await rows()).some(({ id, busy }) => id === works && !busy), 240_000)
    if (!(await answered(works))) throw new Error('its answer is missing')
    await page.screenshot({ path: 'updated.png' })
    console.log(`✓ ${OLD} became ${NEW}, and nothing was lost.`)
  }
} catch (error) {
  process.exitCode = 1
  const tail = (path) => (existsSync(path) ? readFileSync(path, 'utf8').slice(-4_000) : 'none')
  console.log(`✗ ${error.stack}\n\nThe app said:\n${app?.said().slice(-3_000)}\n\nIts log:\n${tail(join(user, 'logs', 'desktop.log'))}\n\nIts engine's log:\n${tail(join(data, 'service.log'))}\n\nAsked for:\n${asked.slice(-20).join('\n')}`)
  await page?.screenshot({ path: 'update.png', timeout: 5_000 }).catch(() => {})
}
app?.app.kill()
await wait(2_000)
drop()
process.exit()
