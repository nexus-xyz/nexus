import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { people, type Person, SAM } from './fake/routes/account'
import { startFake } from './fake/server'
import { hashOf } from './hash'
import { launch, needScreen } from './launch'

// Two people of one organization in the window of the app, one after the other, on the real engine (`npm run build`
// first): each finds their own sessions and schedules, and nothing of the other shows, also not for a moment.
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-two-people.ts
// `npm run sign-in:check` asks the engine the same, with no window.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY, and NEXUS_FAKE_CLAUDE when it is somewhere else.`)
needScreen()

const ANA: Person = { id: 'u_ana', name: 'Ana Lima', email: 'ana@example.com' }
const fake = await startFake()
const base = fake.at('signed-out')
const gateway = people(await fake.world(base))
const { app, page, home, close } = await launch(base, '/', async (home) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, NEXUS_API_KEY: '', PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
page.setDefaultTimeout(30_000)
const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog, shell }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  // Nobody's browser opens.
  shell.openExternal = () => Promise.resolve()
}, project)

const main = page.getByRole('main')
const dialog = page.getByRole('dialog')
const list = page.getByRole('navigation', { name: 'Sessions' })
const rail = page.getByRole('navigation', { name: 'Main' })
const box = page.locator('main textarea:not([inert] *)')
const go = (to: string) => page.evaluate((to) => void (location.hash = to), to)
const none = main.getByText('No schedules yet')
const loading = main.getByRole('status', { name: 'Loading schedules' })

/** The page without an account. */
const start = page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ })
const signIn = async (who: Person) => {
  gateway.next = who
  await start.click()
  await rail.getByRole('button', { name: new RegExp(`^${who.name}`) }).waitFor()
}
const signOut = async (who: Person) => {
  await rail.getByRole('button', { name: new RegExp(`^${who.name}`) }).click()
  await page.getByRole('menuitem', { name: 'Sign out' }).click()
  await start.waitFor()
  // The page of before and its notices fade out.
  await page.waitForTimeout(1_000)
}
/** From now on the page notes each time that one of these words is drawn. */
const never = (...words: string[]) =>
  page.evaluate((words) => {
    const seen = window as unknown as { seen: string[]; watch?: MutationObserver }
    seen.seen = []
    seen.watch?.disconnect()
    const look = () => { for (const word of words) if (document.body.innerText.includes(word)) {
      const at = Array.from(document.querySelectorAll<HTMLElement>('body *')).findLast((one) => one.innerText?.includes(word))
      seen.seen.push(`${word} in ${at?.parentElement?.outerHTML.slice(0, 300)}`)
    } }
    look()
    seen.watch = new MutationObserver(look)
    seen.watch.observe(document.body, { childList: true, subtree: true, characterData: true })
  }, words)
const seen = () => page.evaluate(() => [...new Set((window as unknown as { seen: string[] }).seen)])
const session: Record<string, string> = {}
/** What each of them makes: a session with an answer, and a schedule. */
async function make(who: string) {
  await go('/')
  await page.getByText('What should we build?').waitFor()
  const folder = main.getByRole('button', { name: /^(bakery|workspace)$/ })
  const open = page.getByRole('button', { name: 'Open a folder' })
  await folder.or(open).first().waitFor()
  if (!(await folder.count())) await open.click()
  await folder.waitFor()
  await box.fill(`hello from ${who}`)
  await box.press('Enter')
  await page.getByRole('log').getByText(/^Worked for/).waitFor({ timeout: 45_000 })
  session[who] = (await hashOf(page)).replace(/^#/, '')
  await go('/settings?section=schedules')
  await main.getByRole('button', { name: 'New schedule' }).first().click()
  await dialog.getByRole('textbox', { name: /^Message/ }).fill(`the loaves of ${who}`)
  await dialog.getByRole('textbox', { name: 'Name' }).fill(`Loaves of ${who}`)
  await dialog.getByRole('button', { name: 'Add schedule' }).and(page.locator(':enabled')).click()
  await dialog.waitFor({ state: 'detached' })
  await main.getByRole('heading', { name: `Loaves of ${who}` }).waitFor()
}
const row = (who: string) => list.getByText(`hello from ${who}`).first()
const schedule = (who: string) => main.getByRole('button', { name: `Loaves of ${who}`, exact: true })
const words = (who: string) => [`hello from ${who}`, `oaves of ${who}`]

const steps: Record<string, () => Promise<unknown>> = {
  'the first one makes a session and a schedule': async () => {
    await signIn(SAM)
    await make('Sam')
  },
  'the second one signs in: neither shows, also not for a moment and not by its address': async () => {
    await signOut(SAM)
    await never(...words('Sam'))
    await signIn(ANA)
    await go('/settings?section=schedules')
    await none.waitFor()
    await go(session.Sam!)
    await page.waitForTimeout(3_000)
    await page.screenshot({ path: 'out/smoke/two-people-address.png' })
    assert.deepEqual(await seen(), [])
    await make('Ana')
    assert.deepEqual(await seen(), [])
  },
  'the first one is back: theirs is here, and nothing of the second one': async () => {
    await signOut(ANA)
    await never(...words('Ana'))
    await signIn(SAM)
    await row('Sam').waitFor()
    await go('/settings?section=schedules')
    await schedule('Sam').waitFor()
    await schedule('Sam').click()
    await main.getByRole('region', { name: 'Message', exact: true }).getByText('the loaves of Sam').waitFor()
    assert.deepEqual(await seen(), [])
  },
  'Gateway does not say yet whose the sign-in is: the schedules load, and nothing says that there are none': async () => {
    await signOut(SAM)
    gateway.unknown = true
    await never('No schedules yet', ...words('Ana'))
    await signIn(SAM)
    await go('/settings?section=schedules')
    await loading.waitFor()
    await page.waitForTimeout(3_000)
    await loading.waitFor()
    await page.screenshot({ path: 'out/smoke/two-people-unknown.png' })
    gateway.unknown = false
    await schedule('Sam').waitFor({ timeout: 90_000 })
    await go('/')
    await row('Sam').waitFor()
    assert.deepEqual(await seen(), [])
  },
}

await mkdir('out/smoke', { recursive: true })
let failed = false
for (const [name, step] of Object.entries(steps)) {
  const at = Date.now()
  try {
    await step()
    console.log(`✓ ${name} (${((Date.now() - at) / 1000).toFixed(1)} s)`)
  } catch (error) {
    failed = true
    console.error(`✗ ${name}\n${(error as Error).stack}\nIt drew: ${JSON.stringify(await seen().catch(String))}`)
    await page.screenshot({ path: 'out/smoke/two-people-failed.png' }).catch(() => {})
    break
  }
}
if (failed) console.error((await readFile(join(home, 'nexus', 'service.log'), 'utf8').catch(() => 'no log')).slice(-1500))
await close()
await fake.close()
process.exit(failed ? 1 : 0)
