import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import type { ElectronApplication } from 'playwright-core'
import { call, type Check, type Checks, desk, pause, until, windows } from './lab'
import { hashOf } from '../hash'

const isPanel = (url: string) => url.includes('surface=panel')
/** Opens Ask Nexus from the tray, as the shortcut does. */
export async function openPanel(app: ElectronApplication) {
  await until(async () => assert.ok(await desk.tray()))
  await desk.clickTray('Ask Nexus')
  const panel = await until(() => {
    const panel = app.windows().find((win) => isPanel(win.url()))
    assert.ok(panel)
    return panel
  })
  panel.setDefaultTimeout(12_000)
  await until(async () => assert.ok((await windows(app)).find(({ url }) => isPanel(url))?.visible))
  return panel
}
const shown = async (app: ElectronApplication) => (await windows(app)).some(({ url, visible }) => isPanel(url) && visible)
const world = (run: Check, name = 'ask') => ({ world: name, run })

export const panel: Checks = {
  'ask nexus: a chip fills and does not send; a message starts a chat; Esc hides it and it stays; Mod+Enter moves it to the app': world(async ({ app, page }) => {
    const panel = await openPanel(app)
    await panel.getByText('Hi Sam,').waitFor()
    await panel.getByRole('button', { name: 'Explain a topic to me' }).click()
    const box = panel.locator('textarea')
    assert.equal(await box.inputValue(), 'Explain a topic to me')
    await box.fill('Say hello')
    await box.press('Enter')
    await panel.getByText('Say hello').waitFor()
    await panel.getByText('Tell me if you want the same change').waitFor()
    // The app's window did not move.
    assert.doesNotMatch(await hashOf(page), /ch_new/)
    await panel.keyboard.press('Escape')
    await until(async () => assert.equal(await shown(app), false))
    // A click on the icon that closed it must not open it again.
    await pause(300)
    await desk.clickTray('Ask Nexus')
    await until(async () => assert.equal(await shown(app), true))
    await panel.getByText('Say hello').waitFor()
    // The window goes away under the key.
    await panel.keyboard.press('Control+Enter').catch(() => {})
    await until(async () => assert.equal(await hashOf(page), '#/session/ch_new_1'))
    await until(async () => assert.equal((await windows(app)).length, 1))
    await page.getByText('Say hello').first().waitFor()
    // The next one is new.
    const next = await openPanel(app)
    await next.getByText('Hi Sam,').waitFor()
    await assert.rejects(call(next, 'app.web.open', { session: 'ch_new_1', address: 'http://localhost:1' }))
  }),

  'ask nexus: "Move here" brings the session of the app\'s window to the panel, both windows open': world(async ({ app, page }) => {
    await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^Explain the cache/ }).first().click()
    await page.getByRole('log').waitFor()
    const panel = await openPanel(app)
    await panel.getByText('Explain the cache').waitFor()
    await panel.getByRole('button', { name: 'Move here' }).click()
    await panel.getByRole('log').waitFor()
    await until(async () => assert.equal(await panel.getByRole('button', { name: 'Move here' }).count(), 0))
    assert.equal((await windows(app)).filter(({ visible }) => visible).length, 2)
  }, 'conversation'),

  'ask nexus: signed out it says so, and leads to the app': world(async ({ app }) => {
    const panel = await openPanel(app)
    await panel.getByText('Ask Nexus requires an account.', { exact: false }).waitFor()
    // The panel can be gone before the click has its answer.
    await panel.getByRole('button', { name: 'Open Nexus' }).click().catch((error: Error) => assert.match(error.message, /has been closed/))
    await until(async () => assert.equal((await windows(app)).length, 1))
  }, 'signed-out'),

  'ask nexus: the shortcut can change, off is off, and nonsense is refused': async ({ app, page }) => {
    const registered = (keys: string) => app.evaluate(({ globalShortcut }, keys) => globalShortcut.isRegistered(keys), keys)
    await call(page, 'app.desktop.setPrefs', { shortcut: 'Alt+Space' })
    assert.equal(await registered('Alt+Space'), true)
    // A real key press on the screen, with no window of the app in front.
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
    execFileSync('xdotool', ['key', 'alt+space'])
    await until(async () => assert.equal(await shown(app), true))
    execFileSync('xdotool', ['key', 'alt+space'])
    await until(async () => assert.equal(await shown(app), false))
    await call(page, 'app.desktop.setPrefs', { shortcut: 'Control+Shift+Y' })
    assert.deepEqual([await registered('Alt+Space'), await registered('Control+Shift+Y')], [false, true])
    await call(page, 'app.desktop.recordShortcut', { on: true })
    assert.equal(await registered('Control+Shift+Y'), false)
    await call(page, 'app.desktop.recordShortcut', { on: false })
    assert.equal(await registered('Control+Shift+Y'), true)
    await call(page, 'app.desktop.setPrefs', { shortcut: 'A' }).catch(() => {})
    await pause(50)
    assert.equal((await call(page, 'app.desktop.state')).prefs.shortcut, 'Control+Shift+Y')
    await call(page, 'app.desktop.setPrefs', { shortcut: null })
    assert.equal(await registered('Control+Shift+Y'), false)
  },
}
