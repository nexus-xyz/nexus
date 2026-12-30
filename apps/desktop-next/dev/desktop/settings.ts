import { strict as assert } from 'node:assert'
import { spawnSync } from 'node:child_process'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import electron from 'electron'
import { call, type Checks, desk, pause, until } from './lab'

// Settings › Appearance, Notifications and Keyboard shortcuts, as a person uses them: at once, in every window, and
// still so after a restart.

const go = (page: Page, to: string) => page.evaluate((to) => void (location.hash = to), to)
const section = (page: Page, id: string) => go(page, `/settings?section=${id}`)
const newWindow = async (app: ElectronApplication, page: Page) => {
  const [next] = await Promise.all([app.waitForEvent('window'), page.keyboard.press('Control+Shift+N')])
  await next.locator('html[data-ready]').waitFor()
  return next
}
/** Quits, and starts the app again with the same folders. */
async function restart(app: ElectronApplication) {
  const env = (await app.evaluate(() => ({ ...process.env }))) as Record<string, string>
  await app.close()
  const next = await _electron.launch({ executablePath: electron as unknown as string, args: ['--no-sandbox', '.'], env, timeout: 20_000 })
  const page = await next.firstWindow()
  page.setDefaultTimeout(12_000)
  await page.locator('html[data-ready]').waitFor()
  return { app: next, page }
}

const look = (page: Page) =>
  page.evaluate(() => {
    const root = document.documentElement
    return { theme: root.dataset.theme ?? 'system', width: root.dataset.width, still: root.hasAttribute('data-reduce-motion'), saved: localStorage.getItem('nexus.settings') ?? '' }
  })
const zoom = (app: ElectronApplication) => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((win) => Math.round(win.webContents.getZoomFactor() * 100)))

/** The height of the system's part of the title bar, in the page's pixels. */
const overlay = (page: Page) =>
  page.evaluate(() => {
    const probe = document.body.appendChild(document.createElement('div'))
    probe.style.cssText = 'position:fixed;visibility:hidden;height:env(titlebar-area-height, 0px)'
    const { height } = probe.getBoundingClientRect()
    probe.remove()
    return Math.round(height)
  })

export const settings: Checks = {
  'settings: the session notification label follows its switch': async ({ page }) => {
    await section(page, 'notifications')
    const sessions = page.getByRole('switch', { name: 'Session notifications', exact: true })
    await sessions.click()
    await page.getByText('Session notifications are off', { exact: true }).waitFor()
    await sessions.click()
    await page.getByText('Session notifications are on', { exact: true }).waitFor()
  },
  'settings: another organization from the pill, and the way back from Personal': async ({ page }) => {
    const pill = page.getByRole('radiogroup', { name: 'Whose settings' })
    const arrow = page.getByRole('button', { name: /^Switch organization/ })
    const to = async (name: RegExp) => {
      await arrow.click()
      await page.getByRole('menuitemcheckbox', { name }).click()
    }
    await section(page, 'members')
    await pill.getByRole('radio', { name: 'Acme', checked: true }).waitFor()
    // A member there: the page stays if they have it, else it is the first one of that organization.
    await to(/^Beta Labs/)
    await pill.getByRole('radio', { name: 'Beta Labs', checked: true }).waitFor()
    await page.getByRole('navigation', { name: 'Settings' }).waitFor()
    assert.match(page.url(), /settings/)
    await to(/^Personal/)
    await page.getByRole('button', { name: 'Switch organization, now Personal' }).waitFor()
    assert.match(page.url(), /settings/)
    await to(/^Acme/)
    await pill.getByRole('radio', { name: 'Acme' }).waitFor()
  },

  'settings: a look changes every window at once, and is the same after a restart': async ({ app, page }) => {
    const second = await newWindow(app, page)
    await section(page, 'appearance')
    await page.getByRole('radio', { name: 'Dark', exact: true }).click()
    await page.getByRole('radio', { name: 'Wide', exact: true }).click()
    await page.getByRole('switch', { name: 'Reduce motion' }).click()
    await page.getByRole('switch', { name: 'Show team in sidebar' }).click()
    // Last: a click by coordinates is a tenth off once the page is larger.
    await page.getByRole('button', { name: 'Larger' }).click()
    await until(async () => {
      for (const one of [page, second]) {
        const now = await look(one)
        assert.deepEqual([now.theme, now.width, now.still], ['dark', 'wide', true])
      }
      assert.deepEqual(await zoom(app), [110, 110])
      // The system's buttons stay as high as the page's bar, but for a part of a pixel.
      for (const one of [page, second]) assert.ok(Math.abs((await overlay(one)) - 36) <= 1, `${await overlay(one)}`)
    })
    // The other window's own write keeps the choice: its sidebar is its own.
    await second.keyboard.press('Control+b')
    await pause(800)
    assert.match((await look(second)).saved, /"team":true/)
    assert.equal(await app.evaluate(({ nativeTheme }) => nativeTheme.themeSource), 'dark')

    const again = await restart(app)
    try {
      const now = await look(again.page)
      assert.deepEqual([now.theme, now.width, now.still], ['dark', 'wide', true])
      assert.match(now.saved, /"team":true/)
      assert.ok((await zoom(again.app)).every((one) => one === 110))
      await section(again.page, 'appearance')
      await again.page.getByRole('radio', { name: 'System', exact: true }).click()
      await until(async () => assert.equal((await look(again.page)).theme, 'system'))
      assert.equal(await again.app.evaluate(({ nativeTheme }) => nativeTheme.themeSource), 'system')
    } finally {
      await again.app.evaluate(({ app }) => app.exit(0)).catch(() => {})
    }
  },

  'settings: each notification switch holds its own back, and lets it through again': async ({ app, page }) => {
    const front = () => app.evaluate(({ BrowserWindow }) => (BrowserWindow.getAllWindows()[0]!.show(), BrowserWindow.getAllWindows()[0]!.focus()))
    const hide = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
    const flip = async (label: string) => {
      await front()
      await section(page, 'notifications')
      await page.getByRole('switch', { name: label, exact: true }).click()
    }
    /** Says `word` in a new session with the window gone, and gives the notifications that came of it. */
    const told = async (word: string) => {
      await front()
      await go(page, '/')
      // A hidden window draws no new page: it must be there before the window goes.
      await page.getByText('What should we build?').and(page.locator(':visible')).waitFor()
      await page.locator('main textarea:not([inert] *)').fill(word)
      await desk.clearNotes()
      await hide()
      await page.locator('main textarea:not([inert] *)').evaluate((field) => void field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true, cancelable: true })))
      // A turn of the fake, and the moment a finished one has to stay finished.
      await pause(6_000)
      return Object.values(await desk.notes()).map((one) => one.body)
    }
    for (const [label, word, body] of [
      ['Needs input', 'permission please', /./],
      ['Finished', 'hello there', /^Finished/],
      ['Errors', 'fail now', /^Stopped/],
    ] as const) {
      await flip(label)
      assert.deepEqual((await told(word)).filter((said) => body.test(said)), [], `${label}: off`)
      await flip(label)
      assert.ok((await told(word)).some((said) => body.test(said)), `${label}: on`)
    }

    await front()
    await section(page, 'notifications')
    await page.getByRole('button', { name: 'Pause' }).click()
    await page.getByRole('menuitem', { name: '1 hour' }).click()
    await page.getByText(/^Paused until/).waitFor()
    assert.deepEqual(await told('permission again'), [], 'paused')
    await front()
    await section(page, 'notifications')
    await page.getByRole('button', { name: 'Resume' }).click()

    const pull = async () => {
      await desk.clearNotes()
      await hide()
      await call(page, 'app.desktop.tellPull', { session: 's', title: 'A pull request', body: 'A check failed', path: '/session/s' })
      await pause(1_000)
      return Object.keys(await desk.notes()).length
    }
    const level = async (to: string) => {
      await front()
      await section(page, 'notifications')
      await page.getByRole('combobox', { name: 'Pull requests' }).click()
      await page.getByRole('option', { name: to, exact: true }).click()
    }
    await level('Off')
    assert.equal(await pull(), 0, 'pull requests: off')
    await level('Every change')
    assert.equal(await pull(), 1, 'pull requests: every change')
  },

  'settings: a global shortcut search and recording errors': async ({ page }) => {
    await section(page, 'shortcuts')
    await page.getByLabel('Search shortcuts').fill('Global shortcut')
    const change = page.getByRole('button', { name: 'Change the shortcut of Ask Nexus,' })
    await change.click()
    await page.keyboard.press('a')
    const refusal = page.getByText(/together with another key/)
    await refusal.waitFor()
    assert.equal(await page.getByText(/No shortcut matches/).count(), 0)
    assert.ok(await refusal.evaluate((el) => el.matches('[role=alert]')))
    await page.keyboard.press('Escape')
    await refusal.waitFor({ state: 'hidden' })
  },
  'settings: a shortcut is changed, used, refused, reset and kept; Ask Nexus turns on and off': async ({ app, page }) => {
    const second = await newWindow(app, page)
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().sort((a, b) => a.id - b.id)[0]!.focus())
    const record = async (name: string, keys: string) => {
      await section(page, 'shortcuts')
      await page.getByRole('button', { name: `Change the shortcut of ${name},` }).click()
      await page.getByText('Press the new shortcut, or Esc to cancel.').waitFor()
      await page.keyboard.press(keys)
    }
    const hash = (one: Page) => one.evaluate(() => location.hash)
    const opens = async (one: Page, keys: string) => {
      await go(one, '/settings?section=appearance')
      await one.getByRole('heading', { name: 'Appearance' }).waitFor()
      await one.keyboard.press(keys)
      await pause(500)
      return !(await hash(one)).includes('settings')
    }
    await record('New session', 'Control+Shift+9')
    await page.getByRole('button', { name: 'Change the shortcut of New session' }).filter({ hasText: 'CtrlShift9' }).waitFor()
    assert.ok(await opens(page, 'Control+Shift+9'), 'the new keys work')
    assert.ok(!(await opens(page, 'Control+n')), 'the old keys do not')
    assert.ok(await opens(second, 'Control+Shift+9'), 'and in the other window')

    await record('Show the Browser', 'Control+Shift+9')
    await page.getByText('“New session” already uses this shortcut.').waitFor()
    await page.keyboard.press('Escape')
    // Its keys are free now: given away, a reset may not make two of them.
    await record('Show changes', 'Control+n')
    await section(page, 'shortcuts')
    await page.getByRole('button', { name: 'Reset', exact: true }).first().waitFor()
    await page.locator('[data-anchor="session.new"], [data-anchor="home.new"], [data-anchor]').filter({ hasText: 'New session' }).getByRole('button', { name: 'Reset' }).click()
    await page.getByText('“Show changes” already uses this shortcut.').waitFor()

    const again = await restart(app)
    try {
      assert.ok(await opens(again.page, 'Control+Shift+9'), 'kept after a restart')
      await section(again.page, 'shortcuts')
      await again.page.getByRole('button', { name: 'Reset all' }).click()
      assert.ok(await opens(again.page, 'Control+n'), 'the usual keys are back')

      const registered = (keys: string) => again.app.evaluate(({ globalShortcut }, keys) => globalShortcut.isRegistered(keys), keys)
      const change = async (keys: string) => {
        await section(again.page, 'shortcuts')
        await again.page.getByRole('button', { name: 'Change the shortcut of Ask Nexus,' }).click()
        await again.page.getByRole('button', { name: 'Change the shortcut of Ask Nexus, press keys' }).waitFor()
        await again.page.getByText('Press the new shortcut, or Esc to cancel.').waitFor()
        await again.page.keyboard.press(keys)
      }
      await change('Control+n')
      await again.page.getByText('“New session” already uses this shortcut.').waitFor()
      await again.page.keyboard.press('Control+c')
      await again.page.getByText('Text boxes use this shortcut.').waitFor()
      await again.page.keyboard.press('Control+Alt+j')
      await until(async () => assert.ok(await registered('CommandOrControl+Alt+J')))
      const shown = () => again.app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().filter((win) => win.isVisible()).length)
      const before = await shown()
      spawnSync('xdotool', ['key', '--clearmodifiers', 'ctrl+alt+j'])
      await until(async () => assert.equal(await shown(), before + 1))
      spawnSync('xdotool', ['key', '--clearmodifiers', 'ctrl+alt+j'])
      await until(async () => assert.equal(await shown(), before))
      await section(again.page, 'shortcuts')
      await again.page.getByRole('button', { name: 'Turn off' }).click()
      await until(async () => assert.ok(!(await registered('CommandOrControl+Alt+J'))))
      assert.equal((await call(again.page, 'app.desktop.state')).prefs.shortcut, null)
    } finally {
      await again.app.evaluate(({ app }) => app.exit(0)).catch(() => {})
    }
  },
}
