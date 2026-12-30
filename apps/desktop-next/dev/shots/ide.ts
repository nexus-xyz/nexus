import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'workbench', path: '/session/cs_bench', size: [1440, 900] as [number, number] }
const ide = (page: Page) => page.getByRole('button', { name: /^(Open|Close) the editor$/ })
const open = async (page: Page) => {
  await ide(page).click()
  await page.getByRole('tree', { name: 'Files' }).waitFor()
}
const file = async (page: Page, ...path: string[]) => {
  for (const part of path) await page.getByRole('treeitem', { name: new RegExp(`^${part.replace('.', '\\.')}`) }).first().click()
}
const wide = async (page: Page, name: string) => (await page.getByRole('region', { name, exact: true }).boundingBox())!.width

export default {
  /** Files, the editor and the session beside each other. */
  open: { ...at, run: async (page) => { await open(page); await file(page, 'src', 'auth', 'login.ts'); await page.locator('.cm-content').waitFor() } },
  empty: { ...at, run: open },
  /** The terminals go under the editor, and the session keeps its height. */
  terminal: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.keyboard.press('Control+Backquote')
      await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor()
    },
  },
  /** Another tool opens beside the editor. */
  pane: {
    ...at,
    size: [1680, 950],
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.keyboard.press('Control+Shift+D')
      await page.getByRole('complementary', { name: 'Session tools' }).waitFor()
      await page.getByRole('region', { name: 'Editor' }).waitFor()
    },
  },
  /** Every size and part: the keys of the edges, a double click back, the files and the session away and back. */
  sizes: {
    ...at,
    run: async (page) => {
      await open(page)
      assert.equal(await wide(page, 'Files'), 224)
      const edge = page.getByRole('separator', { name: 'Resize the session' })
      const before = Number(await edge.getAttribute('aria-valuenow'))
      await edge.focus()
      await page.keyboard.press('ArrowLeft')
      assert.equal(Number(await edge.getAttribute('aria-valuenow')), before + 16)
      await edge.dblclick()
      assert.equal(Number(await edge.getAttribute('aria-valuenow')), before)
      await page.keyboard.press('Control+b')
      await page.getByRole('region', { name: 'Files', exact: true }).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'Show files' }).click()
      await page.getByRole('region', { name: 'Files', exact: true }).waitFor()
      await page.getByRole('button', { name: 'Hide the session' }).click()
      await page.getByRole('textbox', { name: /message|Ask/i }).first().waitFor({ state: 'hidden' })
    },
  },
  /** The selected code goes to the message box, and the session comes back for it. */
  selection: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+Home')
      for (let i = 0; i < 3; i++) await page.keyboard.press('Shift+ArrowDown')
      await page.keyboard.press('Control+Shift+L')
      await page.waitForFunction(() => /^src\/auth\/login\.ts:1-3\n```ts\n/.test(document.querySelector<HTMLTextAreaElement>('textarea[data-composer]')?.value ?? ''))
      await page.waitForFunction(() => !!document.activeElement?.closest('[data-composer]'))
    },
  },
  /** Leaving it brings the side pane back as it was. */
  left: {
    ...at,
    run: async (page) => {
      await page.keyboard.press('Control+Shift+D')
      await page.getByRole('complementary', { name: 'Session tools' }).waitFor()
      await open(page)
      await page.getByRole('complementary', { name: 'Session tools' }).waitFor({ state: 'detached' })
      await ide(page).click()
      await page.getByRole('complementary', { name: 'Session tools' }).waitFor()
      await page.getByRole('button', { name: 'Hide sidebar' }).waitFor()
    },
  },
  /** What changed since the last commit, who wrote the line, and a problem with what the language server says about it. */
  code: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('[data-mark=modified]').first().waitFor()
      await page.locator('.cm-line').first().click()
      await page.getByText(/^Sam Example · 2025-11-\d\d · Start of the site$/).waitFor()
      await page.locator('.cm-line').nth(5).click()
      await page.keyboard.press('End')
      await page.keyboard.type('; unknownName')
      await page.locator('[data-problem=error]').waitFor()
      await page.getByText('Uncommitted changes').waitFor()
      await page.locator('[data-problem=error]').hover()
      await page.getByText("Cannot find name 'unknownName'. (ts)").waitFor()
      await page.getByRole('button', { name: 'Format' }).waitFor()
    },
  },
  complete: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('.cm-line').nth(7).click()
      await page.keyboard.press('End')
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'Format' }).waitFor()
      await page.keyboard.type('se', { delay: 60 })
      await page.getByRole('option', { name: /searchParams/ }).waitFor()
    },
  },
  /** Suggestions are off until the person turns them on. Tab takes one. */
  suggest: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'next.ts')
      await page.getByRole('button', { name: 'AI suggestions' }).click()
      await page.getByRole('button', { name: 'AI suggestions', pressed: true }).waitFor()
      await page.locator('.cm-line').nth(2).click()
      await page.keyboard.press('End')
      await page.keyboard.type(';')
      await page.locator('[data-suggestion]').waitFor()
      await page.keyboard.press('Tab')
      await page.getByText("reason: 'left'").waitFor()
      await page.locator('[data-suggestion]').waitFor({ state: 'detached' })
      await page.keyboard.press('Control+End')
      await page.keyboard.type('se')
      await page.locator('[data-suggestion]').waitFor()
    },
  },
  vim: {
    ...at,
    settings: { vim: true },
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      const mode = page.getByLabel('Vim mode')
      await mode.getByText('NORMAL').waitFor()
      await page.locator('.cm-line').first().click()
      await page.keyboard.type('dd')
      await page.waitForFunction(() => document.querySelector('.cm-line')?.textContent?.includes('verify'))
      await page.keyboard.type('Oword')
      await mode.getByText('INSERT').waitFor()
      await page.keyboard.press('Escape')
      await mode.getByText('NORMAL').waitFor()
      // The app's own keys stay the app's.
      await page.keyboard.press('Control+f')
      await page.getByRole('textbox', { name: 'Find in this file' }).waitFor()
      await page.keyboard.press('Escape')
      await page.keyboard.press('Control+s')
      await page.getByRole('button', { name: 'Save' }).waitFor({ state: 'detached' })
      await page.keyboard.type('Vj')
      await mode.getByText('VISUAL LINE').waitFor()
    },
  },
  /** A project before its first session: its files to read. Terminals start with the session. */
  project: {
    ...at,
    path: '/',
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.getByText('You can edit after the session starts').waitFor()
      await page.locator('.cm-content[contenteditable="true"]').waitFor()
      assert.equal(await page.getByRole('button', { name: 'Search in the text of files' }).count(), 0)
      assert.equal(await page.getByRole('button', { name: 'Show the terminal' }).count(), 0)
    },
  },
  /** The session that starts there has the IDE too, with the same file. */
  started: {
    ...at,
    path: '/',
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('textarea[data-composer]').fill('Keep the address after a sign-in')
      await page.keyboard.press('Enter')
      await page.waitForURL(/session/)
      await page.getByRole('region', { name: 'Editor' }).getByText('login.ts').first().waitFor()
      const line = page.getByRole('log').getByRole('status').filter({ hasText: 'Thinking' })
      await line.waitFor({ state: 'attached' })
      assert.ok(await line.evaluate((node) => node.clientWidth > 0 && node.scrollWidth <= node.clientWidth), 'the activity overlaps the time')
    },
  },
  filter: { ...at, run: async (page) => { await open(page); await page.getByRole('textbox', { name: 'Filter files' }).fill('log'); await page.getByRole('treeitem', { name: /^login\.ts/ }).waitFor() } },
  /** A small window: each part keeps its least width. */
  small: { ...at, size: [820, 620], run: async (page) => { await open(page); await file(page, 'package.json'); await page.locator('.cm-content').waitFor() } },
} satisfies Shots
