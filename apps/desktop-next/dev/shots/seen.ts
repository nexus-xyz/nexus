import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What the side pane does when the person presses it: each state checks its own result.

const at = { world: 'workbench', path: '/session/cs_bench' }
const wide = { size: [1600, 900] as [number, number], settings: { paneWidth: 700 } }
const show = (page: Page) => page.getByRole('button', { name: 'Show the side pane' }).click()
const tab = async (page: Page, name: string) => {
  await show(page)
  await page.getByRole('tab', { name: new RegExp(`^${name}`) }).click()
}
const terminal = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the terminal' }).waitFor()
  await page.keyboard.press('Control+Backquote')
  await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor()
}
const expect = (ok: boolean, what: string) => {
  if (!ok) throw new Error(what)
}

export default {
  'diff-filter': {
    ...at,
    run: async (page) => {
      await tab(page, 'Changes')
      await page.getByRole('button', { name: 'File list' }).click()
      await page.getByRole('textbox', { name: 'Filter by path' }).fill('next')
      await page.getByText('1 of 4 files').waitFor()
    },
  },
  'diff-find': {
    ...at,
    run: async (page) => {
      await tab(page, 'Changes')
      await page.getByText('safeNext').first().waitFor()
      await page.getByRole('button', { name: 'Find in changes' }).click()
      await page.getByRole('textbox', { name: 'Find in changes' }).fill('safeNext')
      await page.getByText(/^1 of \d+$/).waitFor()
      await page.getByRole('textbox', { name: 'Find in changes' }).press('Enter')
      await page.getByText(/^2 of \d+$/).waitFor()
    },
  },
  pinned: {
    ...at,
    ...wide,
    run: async (page) => {
      await tab(page, 'Files')
      await page.getByRole('treeitem', { name: /^package\.json/ }).dblclick()
      await page.getByRole('treeitem', { name: /^README\.md/ }).click()
      await page.getByRole('tab', { name: /package\.json/ }).waitFor()
      await page.getByRole('tab', { name: /README\.md/ }).waitFor()
    },
  },
  'pane-keys': {
    ...at,
    size: [1600, 900],
    run: async (page) => {
      await show(page)
      const handle = page.getByRole('separator', { name: 'Resize the pane' })
      const pane = page.getByRole('complementary', { name: 'Session tools' })
      const width = async () => Math.round((await pane.boundingBox())!.width)
      await handle.press('End')
      expect((await width()) === 900, `End gave ${await width()}`)
      await handle.press('ArrowRight')
      expect((await width()) === 884, `Right gave ${await width()}`)
      await handle.press('Home')
      expect((await width()) === 360, `Home gave ${await width()}`)
    },
  },
  'terminal-rename': {
    ...at,
    ...wide,
    run: async (page) => {
      await terminal(page)
      await page.getByRole('tab', { name: 'Terminal 1' }).dblclick()
      await page.getByRole('textbox', { name: 'Terminal name' }).fill('server')
      await page.getByRole('textbox', { name: 'Terminal name' }).press('Enter')
      await page.getByRole('tab', { name: 'server' }).waitFor()
    },
  },
  'terminal-menu': {
    ...at,
    ...wide,
    run: async (page) => {
      await terminal(page)
      await page.getByRole('tabpanel', { name: 'Terminal 1' }).click({ button: 'right', position: { x: 60, y: 60 } })
      for (const item of ['Copy', 'Add to the session', 'Paste', 'Clear']) await page.getByRole('menuitem', { name: new RegExp(`^${item}`) }).waitFor()
    },
  },
  'command-rename': {
    ...at,
    ...wide,
    run: async (page) => {
      await tab(page, 'Commands')
      await page.getByRole('button', { name: 'More for npm run dev' }).click()
      await page.getByRole('menuitem', { name: 'Rename' }).click()
      await page.getByRole('textbox', { name: 'Command name' }).fill('dev server')
      await page.getByRole('textbox', { name: 'Command name' }).press('Enter')
      await page.getByRole('button', { name: 'More for dev server' }).click()
      await page.getByRole('menuitem', { name: 'Hide from the agent' }).click()
      await page.getByText('Hidden from agent').waitFor()
    },
  },
  'command-take': {
    ...at,
    ...wide,
    run: async (page) => {
      await tab(page, 'Commands')
      await page.getByRole('button', { name: 'npm run dev', exact: true }).click()
      await page.getByRole('button', { name: 'Use shell' }).click()
      await page.getByRole('button', { name: 'Give control back to the agent' }).waitFor()
    },
  },
  'command-remove': {
    ...at,
    ...wide,
    run: async (page) => {
      await tab(page, 'Commands')
      await page.getByRole('tab', { name: 'History' }).click()
      await page.getByRole('button', { name: 'More for npm test -- auth' }).click()
      await page.getByRole('menuitem', { name: 'Remove' }).click()
      await page.getByRole('button', { name: 'More for npm test -- auth' }).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'Undo' }).click()
      await page.getByRole('button', { name: 'More for npm test -- auth' }).waitFor()
    },
  },
  'command-keys': {
    ...at,
    ...wide,
    run: async (page) => {
      await tab(page, 'Commands')
      await page.getByRole('button', { name: 'npm run dev', exact: true }).waitFor()
      await page.getByRole('button', { name: 'npm run dev', exact: true }).focus()
      await page.keyboard.press('/')
      const search = page.getByRole('textbox', { name: 'Search commands' })
      await search.fill('auth')
      await page.getByText('No command matches “auth”').waitFor()
      await page.getByRole('button', { name: 'Show in History' }).click()
      await page.getByRole('button', { name: 'npm test -- auth', exact: true }).focus()
      await page.keyboard.press('Escape')
      expect((await search.inputValue()) === '', 'Escape did not clear the search')
      await page.getByRole('button', { name: 'npm test -- auth', exact: true }).press('Enter')
      await page.getByRole('button', { name: 'npm test -- auth', exact: true, expanded: true }).waitFor()
      await page.keyboard.press('Escape')
      await page.getByRole('button', { name: 'npm test -- auth', exact: true, expanded: false }).waitFor()
    },
  },
  'command-declined': {
    world: 'workbench',
    path: '/session/cs_asks',
    ...wide,
    run: async (page) => {
      await page.getByRole('button', { name: 'Decline all' }).click()
      await tab(page, 'Commands')
      await page.getByRole('tab', { name: 'History' }).click()
      await page.getByRole('button', { name: 'git tag v2.1.0', exact: true }).click()
      await page.getByText('Declined, so it never ran.', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Delete declined' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByText('No command history').waitFor()
    },
  },
  palette: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('dialog').getByRole('combobox').fill('show')
      for (const name of [/Show changes/, /Show or hide the terminal/]) await page.getByRole('option', { name }).waitFor()
    },
  },
} satisfies Shots
