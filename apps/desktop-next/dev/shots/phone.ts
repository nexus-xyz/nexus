import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import { touch } from './phone-composer'
import type { Shots } from './shots'

// One thing at a time under a finger: the editor has the page, and the filters of Artifacts are behind one button.

const size: [number, number] = [390, 780]
const session = { world: 'workbench', path: '/session/cs_bench', size }

const inside = async (page: Page) => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'The page scrolls sideways')

const editor = async (page: Page) => {
  await touch(page)
  await page.getByRole('button', { name: 'Session options' }).click()
  await page.getByRole('menuitem', { name: /editor/ }).click()
  await page.getByRole('tree', { name: 'Files' }).waitFor()
}

export default {
  editor: { ...session, run: async (page) => { await editor(page); await inside(page) } },
  /** A file takes the place of the list, and the session comes back when the editor is closed. */
  'editor-file': {
    ...session,
    run: async (page) => {
      await editor(page)
      for (const part of ['src', 'auth', 'login.ts']) await page.getByRole('treeitem', { name: new RegExp(`^${part}`) }).first().click()
      await page.locator('.cm-content').waitFor()
      await inside(page)
    },
  },
  'editor-left': {
    ...session,
    run: async (page) => {
      await editor(page)
      await page.getByRole('button', { name: 'Close the editor' }).click()
      await page.locator('main textarea[data-composer]').waitFor()
    },
  },
  pane: {
    ...session,
    run: async (page) => {
      await touch(page)
      await page.keyboard.press('Control+Shift+D')
      const pane = page.getByRole('complementary', { name: 'Session tools' })
      await pane.waitFor()
      assert.equal((await pane.boundingBox())!.width, page.viewportSize()!.width)
    },
  },
  filters: {
    world: 'gallery',
    refused: '404',
    path: '/library?tab=yours',
    size,
    run: async (page) => {
      await touch(page)
      await page.getByRole('button', { name: 'Filters', exact: true }).click()
      const choices = page.getByRole('dialog')
      await choices.getByRole('combobox', { name: 'Type' }).click()
      await page.getByRole('option', { name: 'Docs' }).click()
      await page.getByRole('button', { name: 'Filters, on' }).waitFor()
      await choices.getByRole('combobox', { name: 'Access' }).waitFor()
    },
  },
  /** What is new in the organization reads whole, on as many lines as it needs. */
  news: {
    world: 'inbox',
    path: '/inbox',
    size: [390, 1300],
    run: async (page) => {
      await touch(page)
      const words = page.getByRole('main').getByRole('button', { name: /account changes/ }).locator('span').last()
      assert.ok(await words.evaluate((el) => el.scrollWidth <= el.clientWidth), 'The news is cut')
    },
  },
} satisfies Shots
