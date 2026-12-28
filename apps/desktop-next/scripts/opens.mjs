// Does a packed app work? Starts it as a person would, with a server that does not answer, goes on without an account,
// and runs a session on the engine that is packed in it. The agent is a small program of ours that is named `claude`
// and comes first on the PATH, where the app looks for the person's own: nothing in the app knows of this check.
// CI runs it on each system after packing (.github/workflows/desktop-next-build.yml).
//
//   node scripts/opens.mjs <the app's program> <picture.png> [Electron's flags]
import { randomUUID } from 'node:crypto'
import { setTimeout as wait } from 'node:timers/promises'
import { ask, engine, madeFolders, startApp } from './packed.mjs'

const [program, picture, ...flags] = process.argv.slice(2)
const { bin, project, drop } = madeFolders()
const started = Date.now()
const app = await startApp(program, { bin, env: { NEXUS_URL: 'http://127.0.0.1:9' }, flags })
const { until } = app

let step = 'a page'
const now = (what) => {
  console.log(`  ${((Date.now() - started) / 1_000).toFixed(1)} s: ${what}`)
}
let page
try {
  page = await app.page()
  page.setDefaultTimeout(30_000)
  step = 'the welcome page'
  await page.getByText('Welcome to Nexus').first().waitFor()
  now('it opens')

  step = 'its own engine'
  await page.getByRole('button', { name: /without an account/i }).click()
  let local
  await until(step, async () => (local = (await ask(page, 'host.state')).local).state === 'ready').catch((error) => {
    throw new Error(`${error.message} The app says: ${JSON.stringify(local)}`)
  })
  // On a computer that has the Nexus app too, this must not be that one's.
  if (!/starting the service: .*[\\/](bin|program[\\/][0-9a-f]{16})[\\/]nexus-host(\.exe)?\s/.test(app.said())) throw new Error('it did not start the engine that is packed in it')
  now('its own engine is connected')

  // Only a release looks for updates. Any other build must say that it has none.
  const { channels, update } = await ask(page, 'app.desktop.state')
  const says = channels.length ? 'updates' : 'none'
  if (says !== (process.env.HAS_UPDATES ?? 'none') || (says === 'none') !== (update.phase === 'off')) throw new Error(`about its updates it says ${JSON.stringify({ channels, update })}`)

  // The folder picker is the system's own window, which no script can press. This is the call that comes after it.
  step = 'a project'
  await engine(page, 'addProject', { folder: project, picked: true, idempotencyKey: randomUUID() })
  await page.getByRole('button', { name: 'Set up later' }).click()
  await page.getByRole('main').getByRole('button', { name: 'small project' }).waitFor()
  now('it has a project')

  step = 'a session'
  const box = page.locator('main textarea[data-composer]:not([inert] *)')
  await box.fill('long shift 1 of 3')
  await box.press('Enter')
  now('the first message went')
  const log = page.locator('[role=log]:not([inert] *)')
  await log.getByText('All done.').waitFor()
  await log.getByText(/^Worked for/).waitFor()
  now('a session ran, and the agent answered')
  await page.screenshot({ path: picture })
  // It must also stay open.
  await wait(2_000)
  if (app.ended()) throw new Error(app.ended())
  console.log('✓ The packed app works, with its own engine.')
} catch (error) {
  process.exitCode = 1
  console.log(`✗ ${step}: ${error.message}\n${app.said().slice(-4_000)}`)
  await page?.screenshot({ path: picture, timeout: 5_000 }).catch(() => {})
}
app.app.kill()
await wait(2_000)
drop()
process.exit()
