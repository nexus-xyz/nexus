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
const at = { world: 'workbench', path: '/session/cs_bench' }
const tall = async (page: Page) => Math.round((await panel(page).boundingBox())!.height)

export default {
  open: { ...at, run: open },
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
      assert.equal(await tall(page), 800)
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
  find: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.locator('.xterm').first().click()
      await page.keyboard.press('Control+Shift+F')
      await page.getByRole('textbox', { name: 'Find in terminal' }).fill('login')
    },
  },
} satisfies Shots
