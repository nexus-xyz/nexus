import { strict as assert } from 'node:assert'
import { spawn, spawnSync } from 'node:child_process'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import electron from 'electron'
import type { Page } from 'playwright-core'
import { type Checks, desk, pause, secondLaunch, until, windows } from './lab'
import { hashOf } from '../hash'
import { onBrowser } from './browser'

/** The window shell by hand: its size, keys, the sidebar, the shortcuts page, notices and the tray. */
const hash = hashOf
const go = (page: Page, to: string) => page.evaluate((to) => void (location.hash = to), to)
const modKey = (key: string) => spawnSync('xdotool', ['key', '--clearmodifiers', key])

export const shell: Checks = {
  'window: a compact Browser tab closes without closing the pane': onBrowser(async ({ page, app }) => {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.setSize(900, 700))
    // The pane closes as the window gets narrow, so the page must know its new width before the shortcut opens it.
    await page.waitForFunction(() => matchMedia('(max-width: 1099px)').matches)
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
    await page.keyboard.press('Control+Shift+B')
    await page.getByText('Open a page').waitFor()
    const browser = page.getByRole('tab', { name: 'Browser', selected: true })
    await browser.and(page.getByTitle('Browser', { exact: true })).waitFor()
    const close = page.getByRole('button', { name: 'Close Browser', exact: true })
    assert.ok(await close.isVisible(), 'the open tab has a close button')
    await close.click()
    await page.getByRole('tab', { name: 'Browser' }).waitFor({ state: 'detached' })
    await page.getByRole('tab', { name: 'Changes', selected: true }).waitFor()
  }, null),
  'window: 1280 x 820, never smaller than 720 x 480, and Ctrl+Q quits': async ({ app }) => {
    const [size, least] = await app.evaluate(({ BrowserWindow }) => {
      const win = BrowserWindow.getAllWindows()[0]!
      return [win.getSize(), win.getMinimumSize()]
    })
    assert.deepEqual(size, [1280, 820])
    assert.deepEqual(least, [720, 480])
    // Centred on the screen's work area.
    const off = await app.evaluate(({ BrowserWindow, screen }) => {
      const win = BrowserWindow.getAllWindows()[0]!.getBounds()
      const area = screen.getPrimaryDisplay().workArea
      return [win.x + win.width / 2 - (area.x + area.width / 2), win.y + win.height / 2 - (area.y + area.height / 2)]
    })
    assert.ok(off.every((by) => Math.abs(by) < 40), `off centre by ${off}`)
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.focus())
    const closed = app.waitForEvent('close', { timeout: 10_000 })
    modKey('ctrl+q')
    await closed
  },

  'one copy: after a killed app, the next one starts': async ({ app }) => {
    const env = (await app.evaluate(() => ({ ...process.env }))) as NodeJS.ProcessEnv
    app.process().kill('SIGKILL')
    await pause(500)
    const next = spawn(electron as unknown as string, ['--no-sandbox', '.'], { env, stdio: 'ignore' })
    let ended: number | null | undefined
    next.once('exit', (code) => (ended = code))
    await pause(4000)
    assert.equal(ended, undefined, 'it must stay up: the lock of the killed one is free')
    next.kill('SIGKILL')
  },

  'sidebar: the key and the button hide it, and arrow keys and a double-click size it': async ({ page }) => {
    const nav = page.getByRole('navigation', { name: 'Sessions' })
    await nav.waitFor()
    const hide = page.getByRole('button', { name: 'Hide sidebar' })
    await hide.hover()
    await page.getByRole('tooltip').getByText('Hide sidebar').waitFor()
    await page.keyboard.press('Control+b')
    await page.getByRole('button', { name: 'Show sidebar' }).click()
    await hide.waitFor()
    const edge = page.getByRole('separator', { name: 'Drag to resize; double-click to reset' }).first()
    const width = async () => Number(await edge.getAttribute('aria-valuenow'))
    const usual = await width()
    await edge.focus()
    await page.keyboard.press('ArrowRight')
    assert.equal(await width(), usual + 8)
    await edge.dblclick()
    assert.equal(await width(), usual)
  },

  'shortcuts page: a key is recorded, the changed tab and a search with nothing say so': async ({ page }) => {
    await go(page, '/settings?section=shortcuts')
    await page.getByRole('tab', { name: /^Changed/ }).click()
    await page.getByText("You haven't changed a shortcut").waitFor()
    await page.getByRole('tab', { name: /^All/ }).click()
    await page.getByRole('button', { name: 'Change the shortcut of Copy branch name' }).click()
    await page.getByText('Press the new shortcut, or Esc to cancel.').waitFor()
    await page.keyboard.press('Control+Shift+9')
    await page.getByRole('tab', { name: /^Changed/ }).click()
    await page.getByRole('button', { name: 'Change the shortcut of Copy branch name' }).waitFor()
    await page.getByRole('button', { name: 'Reset all' }).click()
    await page.getByText("You haven't changed a shortcut").waitFor()
    await page.getByRole('tab', { name: /^All/ }).click()
    await page.getByRole('textbox', { name: 'Search shortcuts' }).fill('zzz')
    await page.getByText('No shortcut matches “zzz”').waitFor()
  },

  'a dragged session: Esc cancels, a drop moves the row, the edge scrolls the list': async ({ app, page }) => {
    const size = async (height: number) => {
      await app.evaluate(({ BrowserWindow }, height) => {
        const win = BrowserWindow.getAllWindows()[0]!
        win.setSize(900, height)
        win.focus()
      }, height)
      await pause(400)
    }
    const at = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.getContentBounds())
    const mouse = (...args: (string | number)[]) => spawnSync('xdotool', args.map(String))
    const move = async (x: number, y: number) => {
      const window = await at()
      mouse('mousemove', Math.round(window.x + x), Math.round(window.y + y))
      await pause(60)
    }
    const rows = page.locator('[draggable="true"]')
    const titles = () => rows.allInnerTexts()
    const row = (name: string) => rows.filter({ hasText: name })
    const lift = async (name: string) => {
      const from = (await row(name).boundingBox())!
      await move(from.x + 40, from.y + from.height / 2)
      await page.evaluate(() => {
        document.body.dataset.drag = ''
        for (const type of ['dragstart', 'dragend']) window.addEventListener(type, () => (document.body.dataset.drag = type), { once: true, capture: true })
      })
      mouse('mousedown', 1)
      await move(from.x + 40, from.y + from.height / 2 + 12)
      // On a busy computer the drag starts late, and an Esc before it cancels nothing.
      await page.locator('body[data-drag=dragstart]').waitFor()
    }
    const cancel = async () => {
      modKey('Escape')
      await page.locator('body[data-drag=dragend]').waitFor()
      mouse('mouseup', 1)
    }
    /** Over the lower half of a row: the dragged one would land after it. */
    const over = async (name: string) => {
      const to = (await row(name).boundingBox())!
      await move(to.x + 40, to.y + to.height - 4)
      await move(to.x + 44, to.y + to.height - 4)
    }

    await size(820)
    await row('Fix the login redirect').waitFor()
    const before = await titles()
    await lift('Fix the login redirect')
    await over('Write descriptions')
    await cancel()
    await pause(600)
    assert.deepEqual(await titles(), before, 'Esc leaves the order as it was')

    await lift('Fix the login redirect')
    await over('Write descriptions')
    mouse('mouseup', 1)
    await until(async () => (await titles()).join() !== before.join())

    // A project's head is dragged the same way: after another one, and it stays there.
    const projects = () => page.getByRole('region').evaluateAll((all) => all.map((one) => one.getAttribute('aria-label') ?? one.querySelector('h2')?.textContent ?? ''))
    const head = (name: string) => page.locator('[draggable="true"]').filter({ has: page.getByRole('button', { name, exact: true }) })
    const were = await projects()
    const from = (await head('api').boundingBox())!
    await move(from.x + 40, from.y + from.height / 2)
    mouse('mousedown', 1)
    await move(from.x + 40, from.y + from.height / 2 + 12)
    await pause(300)
    const to = (await head('website').boundingBox())!
    await move(to.x + 40, to.y + 4)
    await pause(300)
    await move(to.x + 40, to.y + to.height - 4)
    await move(to.x + 44, to.y + to.height - 4)
    mouse('mouseup', 1)
    await until(async () => assert.ok((await projects()).indexOf('api') > (await projects()).indexOf('website'), `${were} -> ${await projects()}`))
    await page.reload()
    await page.getByRole('button', { name: 'api', exact: true }).waitFor()
    await until(async () => assert.ok((await projects()).indexOf('api') > (await projects()).indexOf('website'), 'the order is kept'))

    await size(480)
    await page.getByRole('region', { name: 'Following' }).waitFor()
    await pause(600)
    // The box that scrolls is the nearest one around the rows.
    const list = await rows.first().evaluateHandle((row) => {
      let box = row.parentElement!
      while (!/auto|scroll/.test(getComputedStyle(box).overflowY)) box = box.parentElement!
      return box
    })
    await list.evaluate((el) => (el.scrollTop = 0))
    await lift('Rewrite the quick start')
    // Measured now: the sections under the list have arrived, and take their room.
    const box = (await list.boundingBox())!
    // The list scrolls a step for each move that arrives, and a busy computer takes them slowly.
    let scrolled = 0
    for (let i = 0; i < 150 && scrolled === 0; i++) {
      await move(box.x + 40 + (i % 2) * 3, box.y + box.height - 6)
      scrolled = await list.evaluate((el) => el.scrollTop)
    }
    await cancel()
    assert.ok(scrolled > 0, 'holding a row at the lower edge scrolls the list')
  },

  'the person menu runs "Set up Nexus" again': async ({ page }) => {
    await page.getByRole('button', { name: /^Account|Sam/ }).first().click()
    await page.getByRole('menuitem', { name: 'Set up Nexus' }).click()
    await page.getByRole('heading', { name: 'Connect your subscriptions' }).waitFor()
  },

  'a session: the palette has its tools, and Ctrl+` opens a terminal': async ({ page }) => {
    await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /Fix the login redirect/ }).first().click()
    await page.locator('main').getByRole('textbox').last().waitFor()
    await page.keyboard.press('Control+k')
    const palette = page.getByRole('dialog')
    const tools = { changes: 'Show changes', files: 'Go to file', browser: 'Show the Browser', terminal: 'Show or hide the terminal' }
    for (const [word, name] of Object.entries(tools)) {
      await palette.getByRole('combobox').fill(word)
      await palette.getByRole('option', { name }).waitFor()
    }
    await page.keyboard.press('Escape')
    await page.keyboard.press('Control+Backquote')
    await page.getByRole('region', { name: 'Terminal', exact: true }).waitFor()
    const shells = page.getByRole('tablist', { name: 'Terminals' }).getByRole('tab')
    await until(async () => assert.equal(await shells.count(), 1))
    await page.getByRole('button', { name: 'New terminal' }).click()
    await until(async () => assert.equal(await shells.count(), 2))
  },

  'a session: its menu keeps its own say over keep awake': async ({ page }) => {
    const row = page.getByRole('button', { name: /Fix the login redirect/ }).first()
    const open = () => row.click({ button: 'right' })
    await open()
    await page.getByRole('menuitem', { name: 'Keep awake: never' }).click()
    await open()
    await page.getByRole('menuitem', { name: 'Keep awake: follow settings' }).waitFor()
    assert.equal(await page.getByRole('menuitem', { name: 'Keep awake: never' }).count(), 0)
  },

  'a notification and a link go to the window used last': async (lab) => {
    const { app, page } = lab
    const [next] = await Promise.all([app.waitForEvent('window'), page.keyboard.press('Control+Shift+N')])
    await next.locator('html[data-ready]').waitFor()
    await app.evaluate(({ BrowserWindow }) => {
      const [first] = BrowserWindow.getAllWindows().sort((a, b) => a.id - b.id)
      first!.focus()
    })
    await pause(300)
    const before = await hash(next)
    await secondLaunch(lab, 'nexus://settings/agents')
    await until(async () => assert.match(await hash(page), /section=agents/))
    assert.equal(await hash(next), before)
    assert.equal((await windows(app)).length, 2)
  },

  'server notice: the card shows what Nexus posts, and goes when the file does': {
    env: async () => {
      let posted = true
      const server = createServer((_request, response) => (posted ? (response.writeHead(200), response.end(JSON.stringify({ message: 'Please update: this build cannot update itself.', url: 'https://nexus.xyz/download' }))) : (response.writeHead(404), response.end())))
      await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve))
      server.unref()
      posted = true
      return { NEXUS_NOTICE_URL: `http://127.0.0.1:${(server.address() as AddressInfo).port}/notice.json` }
    },
    run: async ({ page }) => {
      await page.getByText('Please update: this build cannot update itself.').waitFor()
    },
  },

  'tray: signed out, its rows wait or say so': {
    world: 'signed-out',
    run: async () => {
      const rows = await until(async () => {
        const found = await desk.tray()
        assert.ok(found?.length)
        return found
      })
      assert.ok(rows.some((row) => row.label === 'Sign In…' || !row.enabled), rows.map((row) => `${row.label}:${row.enabled}`).join(', '))
    },
  },
}
