import { strict as assert } from 'node:assert'
import { cp, mkdir, readdir } from 'node:fs/promises'
import { basename, join } from 'node:path'
import type { ElectronApplication, Page } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { type Launched, launch, launchOnboarding, needScreen } from './launch'
import { buildPage } from './page'
import { sound } from './sound'

// `npm run smoke`: the main path, by hand as it were, in Electron (`npm run build` first) and in a browser. Both use the
// fake. `npm run smoke browser` runs one.

needScreen()
const only = process.argv[2]

const box = (page: Page) => page.locator('main textarea:not([inert] *)')
async function say(page: Page, text: string) {
  await box(page).fill(text)
  await box(page).press('Enter')
}
const button = (page: Page, name: string | RegExp) => page.getByRole('button', { name, exact: typeof name === 'string' })

/** The app has buttons for it. In a browser they are the browser's own, and the page has only the keys. */
const go = async (page: Page, way: 'Back' | 'Forward') => ((await button(page, way).count()) ? button(page, way).click() : page.keyboard.press(way === 'Back' ? 'ControlOrMeta+[' : 'ControlOrMeta+]'))

const steps: Record<string, (page: Page) => Promise<unknown>> = {
  'shows sessions of this computer and the cloud': async (page) => {
    await button(page, /^Fix the login redirect/).waitFor()
    await button(page, /^Rewrite the quick start/).waitFor()
  },
  'starts a session, and allows a command with the keyboard': async (page) => {
    // It opens in the project they last wrote in. The one of the message box: the sidebar has that name too, and is there first.
    await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
    await page.getByRole('option', { name: 'api', exact: true }).click()
    await say(page, 'Install it, ask for permission')
    await page.getByRole('group', { name: 'Claude Code wants to run a command' }).waitFor()
    // A press right after the card comes, or while somebody types, does not count (features/session/approval.ts).
    await page.waitForTimeout(1_800)
    await box(page).press('ControlOrMeta+Enter')
    await page.getByText(/^Worked for/).waitFor()
    assert.equal(await page.getByRole('group', { name: /wants to/ }).count(), 0)
    await page.getByText('Tell me if you want the same change').waitFor()
  },
  'stops a long answer with Escape, and keeps what came': async (page) => {
    await say(page, 'stream a lot')
    await page.getByRole('heading', { name: 'Part 2', exact: true }).waitFor()
    await box(page).press('Escape')
    await page.getByText('Stopped', { exact: true }).waitFor()
    assert.ok((await page.getByRole('heading', { name: 'Part 2', exact: true }).count()) === 1)
  },
  'queues a message while a turn runs, and sends it after': async (page) => {
    await say(page, 'First thing')
    await button(page, 'Stop').waitFor()
    await box(page).fill('Second thing')
    await box(page).press('ControlOrMeta+Enter')
    await page.getByRole('list', { name: 'Queued messages' }).getByText('Second thing').waitFor()
    await page.getByRole('log').getByText('Second thing').waitFor()
    await page.getByRole('list', { name: 'Queued messages' }).waitFor({ state: 'detached' })
  },
  'goes back and forward': async (page) => {
    await button(page, /^Pick a date library/).click()
    await page.getByRole('radio', { name: /Luxon/ }).waitFor()
    await go(page, 'Back')
    await page.getByRole('log').getByText('Second thing').waitFor()
    await go(page, 'Forward')
    await page.getByRole('radio', { name: /Luxon/ }).click()
    await button(page, 'Submit answer').click()
    await page.getByRole('radio', { name: /Luxon/ }).waitFor({ state: 'detached' })
  },
  'finds a session in the palette': async (page) => {
    await page.keyboard.press('ControlOrMeta+k')
    await page.keyboard.type('login')
    await page.getByRole('option', { name: /Fix the login redirect/ }).waitFor()
    await page.keyboard.press('Enter')
    await page.getByText('All 48 tests pass.').waitFor()
    assert.equal(await page.title(), 'Fix the login redirect · Nexus')
  },
  'renames it, and the sidebar follows': async (page) => {
    await button(page, 'Session options').click()
    await page.getByRole('menuitem', { name: 'Rename' }).click()
    await page.getByRole('textbox', { name: 'Session title' }).fill('Fix sign-in')
    await page.keyboard.press('Enter')
    await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'Fix sign-in', exact: true }).waitFor()
  },
  'makes the sidebar wider, with a row under the pointer': async (page) => {
    const grip = page.getByRole('separator', { name: /^Drag to resize/ }).first()
    const row = (await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'Fix sign-in', exact: true }).boundingBox())!
    const { x } = (await grip.boundingBox())!
    const before = Number(await grip.getAttribute('aria-valuenow'))
    await page.mouse.move(x + 3, row.y + row.height / 2)
    await page.mouse.down()
    await page.mouse.move(x + 63, row.y + row.height / 2, { steps: 6 })
    await page.mouse.up()
    assert.equal(Number(await grip.getAttribute('aria-valuenow')), before + 60)
    await grip.dblclick()
    assert.equal(Number(await grip.getAttribute('aria-valuenow')), before)
  },
  'archives it, and opens the settings': async (page) => {
    await button(page, 'Session options').click()
    await page.getByRole('menuitem', { name: 'Archive' }).click()
    await page.getByText('What should we build?').waitFor()
    await page.keyboard.press('ControlOrMeta+,')
    await page.getByRole('heading', { name: 'Appearance' }).waitFor()
  },
  'opens a project, and the tab of the window says its name': async (page) => {
    await page.evaluate(() => (location.hash = '/project/pr_docs'))
    await page.getByRole('navigation', { name: 'Project settings' }).getByRole('button', { name: 'Members', exact: true }).waitFor()
    // The page list shows before the project loads: its name in the heading says it has.
    await page.getByRole('heading', { level: 1, name: 'docs', exact: true }).waitFor()
    assert.equal(await page.title(), 'docs · Nexus')
  },
}

async function run(name: string, page: Page): Promise<boolean> {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(String(error)))
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  for (const [step, act] of Object.entries(steps)) {
    try {
      await act(page)
      await sound(page)
      assert.deepEqual(errors, [])
      console.log(`✓ ${name}: ${step}`)
    } catch (error) {
      await mkdir('out/smoke', { recursive: true })
      await page.screenshot({ path: `out/smoke/${name}.png` })
      console.error(`✗ ${name}: ${step}\n${String(error).split('\n').slice(0, 6).join('\n')}\n${errors.join('\n')}\nSee out/smoke/${name}.png`)
      return false
    }
  }
  return true
}

/**
 * What a failed first launch leaves behind: a picture, the app's logs, and whether its window shows and draws. A click
 * that waits for a "stable" button for ever is a page that draws no frames. Each part has its own time limit.
 */
async function evidence({ app, page, home }: Launched) {
  await mkdir('out/smoke', { recursive: true })
  const soon = (work: Promise<unknown>) => Promise.race([work.catch(String), new Promise((done) => setTimeout(done, 5_000, 'no answer in 5 s').unref())])
  const windows = await soon(app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((win) => ({ visible: win.isVisible(), focused: win.isFocused(), loading: win.webContents.isLoading() }))))
  const drawn = await soon(
    page.evaluate(
      () =>
        new Promise((done) => {
          let frames = 0
          const tick = () => (frames++, requestAnimationFrame(tick))
          requestAnimationFrame(tick)
          setTimeout(() => done({ framesIn2s: frames, hidden: document.hidden, text: document.body.innerText.slice(0, 300) }), 2_000)
        }),
    ),
  )
  console.error(`first launch: windows ${JSON.stringify(windows)}, page ${JSON.stringify(drawn)}`)
  await soon(page.screenshot({ path: 'out/smoke/first-launch.png', timeout: 4_000 }))
  const logs = (await readdir(home, { recursive: true })).filter((file) => file.endsWith('.log'))
  for (const file of logs) await soon(cp(join(home, file), join('out/smoke', `first-launch-${basename(file)}`)))
}

/** The one window that a page may open (features/library/Presenter.tsx): it is locked in, and has no way to the app. */
async function speaker(app: ElectronApplication, page: Page): Promise<boolean> {
  const open = (name: string, url = '') => page.evaluate(([to, as]) => window.open(to, as) !== null, [url, name] as const)
  assert.equal(await open('another'), false)
  const [win] = await Promise.all([app.waitForEvent('window'), open('nexus-presenter')])
  const handle = await app.browserWindow(win)
  const rights = await handle.evaluate(({ webContents }) => {
    const { sandbox, contextIsolation, nodeIntegration, preload } = (webContents as unknown as { getLastWebPreferences(): Electron.WebPreferences }).getLastWebPreferences()
    return { sandbox, contextIsolation, nodeIntegration: !!nodeIntegration, preload: !!preload }
  })
  assert.deepEqual(rights, { sandbox: true, contextIsolation: true, nodeIntegration: false, preload: false })
  assert.deepEqual(await win.evaluate(() => ['nexus' in window, 'require' in window, window.open('about:blank', 'nexus-presenter-2') !== null]), [false, false, false])
  await win.evaluate(() => void (location.href = 'https://example.invalid/'))
  await win.waitForTimeout(300)
  assert.equal(win.url(), 'about:blank')
  await win.close()
  console.log("✓ electron: the speaker's window is locked in")
  return true
}

const page = only === 'electron' ? undefined : await buildPage()
const fake = await startFake({ page: page?.folder, pace: 0.4 })
const inBrowser = async () => {
  const browser = await openBrowser()
  const tab = await browser.newPage({ viewport: { width: 1280, height: 800 } })
  tab.setDefaultTimeout(12_000)
  await tab.goto(`${fake.origin}/?world=default`)
  return run('browser', tab).finally(() => browser.close())
}
const inElectron = async () => {
  const first = await launchOnboarding(fake)
  try {
    await first.page.getByRole('heading', { name: 'Welcome to Nexus' }).waitFor()
    await first.page.locator('[type=submit]').first().click()
    await button(first.page, 'Continue').click()
    await button(first.page, 'Connect GitHub').click()
    await first.page.getByRole('heading', { name: 'GitHub is connected' }).waitFor()
    await button(first.page, 'Continue').click()
    await first.page.getByRole('heading', { name: 'Connect your work' }).waitFor()
    await button(first.page, 'Continue').click()
    await first.page.getByText(/^I read GitHub and found/).waitFor()
    console.log('✓ electron: first launch to a session with Nexus')
  } catch (error) {
    await evidence(first)
    throw error
  } finally {
    await first.close()
  }
  const { app, page, close } = await launch(fake.at('default'))
  try {
    return (await run('electron', page)) && (await speaker(app, page))
  } finally {
    await close()
  }
}
const results = await Promise.all([...(only === 'electron' ? [] : [inBrowser()]), ...(only === 'browser' ? [] : [inElectron()])])
await Promise.all([fake.close(), page?.remove()])
process.exit(results.every(Boolean) ? 0 : 1)
