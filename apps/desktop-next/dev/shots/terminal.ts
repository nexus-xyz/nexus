import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const panel = (page: Page) => page.getByRole('region', { name: 'Terminal', exact: true })
const open = async (page: Page) => {
  // The key does nothing before the session's computer has said that it has terminals.
  await page.getByRole('button', { name: 'Show the terminal' }).waitFor()
  await page.keyboard.press('Control+Backquote')
  await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor()
}
const find = async (page: Page) => {
  await open(page)
  await page.locator('.xterm').first().click()
  await page.keyboard.press('Control+Shift+F')
  return page.getByRole('textbox', { name: 'Find in terminal' })
}
const at = { world: 'workbench', path: '/session/cs_bench' }
const tall = async (page: Page) => Math.round((await panel(page).boundingBox())!.height)

// Hold the exit of the shell until the person has chosen where to type.
async function readyToExit(page: Page) {
  let exit: (() => void) | undefined
  await page.routeWebSocket(/\/engine$/, (socket) => {
    const server = socket.connectToServer()
    server.onMessage((message) => {
      const frame = JSON.parse(String(message)) as { event?: string; sub?: number; payload?: { terminal: string } }
      if (frame.event === 'terminalOutput' && frame.payload?.terminal === 'tm_sh')
        exit = () => socket.send(JSON.stringify({ sub: frame.sub, event: 'terminalExit', payload: { terminal: 'tm_sh', exitCode: 0 } }))
      socket.send(message)
    })
  })
  await page.reload()
  await open(page)
  assert.ok(exit)
  return exit
}

async function grip(page: Page, right: boolean) {
  await open(page)
  await panel(page)
    .getByRole('button', { name: right ? 'Split right' : 'Split down' })
    .click()
  const edge = page.getByRole('separator', { name: 'Resize the terminals', exact: true })
  const box = (await edge.boundingBox())!
  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  await page.mouse.move(x + (right ? 2 : 0), y + (right ? 0 : 2))
  for (const by of [-2, 2]) {
    const point = { x: x + (right ? by : 0), y: y + (right ? 0 : by) }
    assert.ok(await edge.evaluate((node, p) => node === document.elementFromPoint(p.x, p.y), point), 'the divider misses a pointer two pixels from its centre')
  }
  await page.mouse.down()
  await page.mouse.move(x + (right ? 18 : 0), y + (right ? 0 : 18))
  await page.mouse.up()
  const moved = (await edge.boundingBox())!
  assert.ok(right ? moved.x > box.x : moved.y > box.y)
}

export default {
  right: { ...at, run: (page) => grip(page, true) },
  down: { ...at, run: (page) => grip(page, false) },
  copy: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.evaluate(() => {
        navigator.clipboard.writeText = async (text) => void (document.body.dataset.copied = text)
      })
      const screen = panel(page).locator('.xterm')
      const copy = page.getByRole('menuitem', { name: 'Copy', exact: true })
      await screen.click({ button: 'right' })
      assert.ok(await copy.isDisabled())
      await page.keyboard.press('Escape')
      const line = (await screen.getByText('git status').first().boundingBox())!
      await page.mouse.click(line.x + 12, line.y + line.height / 2, { clickCount: 3 })
      await page.mouse.click(line.x + 12, line.y + line.height / 2, { button: 'right' })
      await copy.click()
      await page.waitForFunction(() => document.body.dataset.copied?.includes('git status'))
      await screen.click()
      await screen.click({ button: 'right' })
      assert.ok(await copy.isDisabled())
    },
  },
  open: { ...at, run: open },
  // The shell that opens under the next tab must not take the next arrow.
  tabs: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'New terminal' }).click()
      const tabs = page.getByRole('tablist', { name: 'Terminals' })
      await tabs.getByRole('tab', { name: 'Terminal 2' }).press('ArrowLeft')
      await page.getByText('git status').first().waitFor()
      assert.equal(await tabs.locator('[aria-selected=true]:focus').count(), 1)
      await page.keyboard.press('ArrowRight')
      await tabs.getByRole('tab', { name: 'Terminal 2', selected: true }).waitFor()
      assert.equal(await tabs.locator('[aria-selected=true]:focus').count(), 1)
    },
  },
  rename: {
    ...at,
    run: async (page) => {
      await open(page)
      const tab = page.getByRole('tab', { selected: true, name: 'Terminal 1' })
      await tab.press('F2')
      const name = page.getByRole('textbox', { name: 'Terminal name' })
      await name.fill('server')
      await name.press('Escape')
      assert.ok(await tab.evaluate((button) => button === document.activeElement))
      await page.keyboard.press('F2')
      await name.fill('server')
      await name.press('Enter')
      assert.ok(await page.getByRole('tab', { name: 'server' }).evaluate((button) => button === document.activeElement))
    },
  },
  remove: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'New terminal' }).click()
      const second = page.getByRole('tab', { name: 'Terminal 2' })
      await second.press('Delete')
      await second.waitFor({ state: 'detached' })
      await page.getByText('git status').first().waitFor()
      assert.ok(await page.getByRole('tab', { name: 'Terminal 1' }).evaluate((button) => button === document.activeElement))
    },
  },
  exit: {
    ...at,
    run: async (page) => {
      const exit = await readyToExit(page)
      const box = page.locator('main textarea[data-composer]')
      await box.fill('Keep typing')
      exit()
      await page.getByRole('button', { name: /Press Enter to start a new one/ }).waitFor()
      assert.ok(await box.evaluate((field) => field === document.activeElement))
    },
  },
  'exit-focused': {
    ...at,
    run: async (page) => {
      const exit = await readyToExit(page)
      await panel(page).locator('.xterm').click()
      exit()
      const restart = page.getByRole('button', { name: /Press Enter to start a new one/ })
      await restart.waitFor()
      assert.ok(await restart.evaluate((button) => button === document.activeElement))
    },
  },
  /** Under the session and the side pane. */
  pane: {
    ...at,
    size: [1600, 900],
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await open(page)
    },
  },
  /** Its key splits, and stops at four. */
  'split-key': {
    ...at,
    size: [1600, 900],
    run: async (page) => {
      await open(page)
      const shells = page.getByRole('button', { name: 'Close this terminal' })
      for (const more of [1, 2, 3]) {
        await page.keyboard.press('Control+Shift+5')
        await shells.nth(more).waitFor({ state: 'attached' })
      }
      await page.keyboard.press('Control+Shift+5')
      await page.waitForTimeout(300)
      if ((await shells.count()) !== 4) throw new Error('A tab took more than four shells')
      const last = panel(page).locator('.xterm').last()
      assert.ok(await last.evaluate((shell) => shell.contains(document.activeElement)), 'the new shell should have the cursor')
      await page.keyboard.type('echo last')
      await last.getByText('echo last').waitFor()
      const shell = (await last.boundingBox())!
      assert.ok(shell.x + shell.width <= page.viewportSize()!.width, 'the new shell is off screen')
    },
  },
  split: {
    ...at,
    size: [1600, 900],
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Split right' }).click()
      await page.getByRole('button', { name: 'Close this terminal' }).nth(1).waitFor({ state: 'attached' })
      await page.keyboard.type('echo hello from the split')
      await page.getByText('echo hello from the split').waitFor()
      const close = page.getByRole('button', { name: 'Close this terminal' }).last()
      assert.equal(await close.evaluate((button) => getComputedStyle(button).opacity), '0')
      await close.focus()
      await page.waitForFunction(() => document.activeElement?.matches('button:focus-visible') && getComputedStyle(document.activeElement).opacity === '1')
      await page.getByRole('button', { name: 'New terminal' }).click()
      await page.getByRole('tab', { name: 'Terminal 2' }).waitFor()
      await page.getByRole('tab', { name: 'Terminal 1' }).click()
      await page.getByText('git status').first().waitFor()
    },
  },
  /** The keys and the edge: taller, all of the page, back, away, and there again at its own height. */
  sizes: {
    ...at,
    run: async (page) => {
      await open(page)
      const usual = await tall(page)
      await page.getByRole('separator', { name: 'Resize the terminal' }).focus()
      await page.keyboard.press('ArrowUp')
      await page.keyboard.press('ArrowUp')
      assert.equal(await tall(page), usual + 32)
      await page.waitForTimeout(500)
      await page.locator('.xterm').first().click()
      await page.keyboard.press('Control+Shift+Backquote')
      await page.getByRole('button', { name: 'Restore the terminal' }).waitFor()
      assert.ok((await tall(page)) > usual + 32)
      assert.equal(await tall(page), await panel(page).evaluate((node) => node.parentElement!.clientHeight))
      await page.keyboard.press('Control+Backquote')
      await panel(page).waitFor({ state: 'detached' })
      await page.waitForFunction(() => !!document.activeElement?.closest('[data-composer]'))
      await page.keyboard.press('Control+Backquote')
      await panel(page).waitFor()
      assert.equal(await tall(page), usual + 32)
    },
  },
  large: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Maximize the terminal' }).click()
      await page.getByRole('button', { name: 'Restore the terminal' }).waitFor()
    },
  },
  /** Shells and their output are there again after a reload. */
  reload: {
    ...at,
    size: [900, 700],
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Split down' }).click()
      await page.getByRole('button', { name: 'Close this terminal' }).nth(1).waitFor({ state: 'attached' })
      await page.keyboard.type('survives')
      await page.getByText('survives').waitFor()
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      // The shots start every load from empty storage, so the panel is hidden again.
      await page.getByRole('button', { name: 'Show the terminal' }).waitFor()
      await page.keyboard.press('Control+Backquote')
      await page.getByRole('tab', { name: 'Terminal 2' }).click()
      await page.getByText('survives').waitFor()
    },
  },
  'find-empty': {
    ...at,
    run: async (page) => {
      const field = await find(page)
      await field.fill('no-such-file-in-the-terminal')
      await page.getByRole('status').filter({ hasText: 'No matches' }).waitFor()
    },
  },
  find: {
    ...at,
    run: async (page) => {
      const field = await find(page)
      await field.fill('login')
      const bar = await field.boundingBox()
      const match = await page.locator('.xterm-rows').getByText('src/auth/login.ts').first().boundingBox()
      assert.ok(bar && match && bar.y >= match.y + match.height, 'Keep the search field below the match on line two')
      await field.fill('not-in-this-terminal')
      const none = page.getByRole('status').filter({ hasText: 'No matches' })
      await none.waitFor()
      await field.fill('login')
      await field.press('Shift+Enter')
      await none.waitFor({ state: 'hidden' })
    },
  },
} satisfies Shots
