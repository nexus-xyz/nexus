import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

const paneRun = (page: Page) => page.getByRole('complementary', { name: 'Session tools' }).getByRole('button', { name: 'Run', exact: true })
const press = async (button: Locator) => {
  await button.waitFor()
  await button.page().waitForTimeout(400)
  await button.click()
}

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: /^Commands/ }).click()
  await page.getByRole('textbox', { name: 'Search commands' }).waitFor()
}
const at = { world: 'workbench', path: '/session/cs_bench' }

export default {
  active: { ...at, run: async (page) => { await open(page); await paneRun(page).waitFor() } },
  run: {
    ...at,
    run: async (page) => {
      await open(page)
      await press(paneRun(page))
      await paneRun(page).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'npm run dev', exact: true }).click()
      await page.getByText('VITE ready').waitFor()
    },
  },
  history: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('tab', { name: 'History' }).click()
      await page.getByRole('button', { name: 'npm test -- auth', exact: true }).click()
      await page.getByText('48 passed').first().waitFor()
    },
  },
  saved: {
    ...at,
    size: [900, 700],
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Add a command' }).click()
      await page.getByRole('textbox', { name: 'Name' }).fill('Tests')
      await page.getByRole('textbox', { name: 'Command' }).fill('npm test')
      await page.getByRole('button', { name: 'Save' }).click()
      await page.getByRole('button', { name: 'Run Tests' }).waitFor()
    },
  },
  /** The same command in search, by its name. */
  savedFound: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Add a command' }).click()
      await page.getByRole('textbox', { name: 'Name' }).fill('Tests')
      await page.getByRole('textbox', { name: 'Command' }).fill('npm test')
      await page.getByRole('button', { name: 'Save' }).click()
      await page.getByRole('button', { name: 'Run Tests' }).waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('combobox', { name: 'Search or jump to' }).fill('run tests')
      await page.getByRole('option', { name: /^Run Tests/ }).waitFor()
    },
  },
  /** Above the message box: a command not all on its row is reviewed first, and "Run all" waits for that. */
  asks: {
    world: 'workbench',
    path: '/session/cs_asks',
    run: async (page) => {
      const tray = page.getByRole('region', { name: 'Commands for you to run' })
      await tray.getByText('3 commands need your approval to run').waitFor()
      if (await tray.getByRole('button', { name: 'Run all' }).count()) throw new Error('"Run all" offered for a command nobody saw.')
      await tray.getByRole('button', { name: 'Review' }).click()
      await tray.getByRole('button', { name: 'Run all' }).waitFor()
    },
  },
  edit: {
    world: 'workbench',
    path: '/session/cs_asks',
    run: async (page) => {
      const tray = page.getByRole('region', { name: 'Commands for you to run' })
      await tray.getByRole('button', { name: 'git tag v2.1.0' }).click()
      await tray.getByRole('button', { name: 'Edit' }).click()
      await tray.getByRole('textbox', { name: 'Command to run' }).fill('git tag v2.1.1')
    },
  },
  'run-all': {
    world: 'workbench',
    path: '/session/cs_asks',
    run: async (page) => {
      const tray = page.getByRole('region', { name: 'Commands for you to run' })
      await tray.getByRole('button', { name: 'Review' }).click()
      await press(tray.getByRole('button', { name: 'Run all' }))
      await tray.waitFor({ state: 'detached' })
    },
  },
  /** One the person allowed and that ended stays for a moment. */
  finished: {
    ...at,
    size: [1600, 900],
    run: async (page) => {
      const tray = page.getByRole('region', { name: 'Commands for you to run' })
      await tray.getByText('1 command needs your approval to run').waitFor()
      if (await tray.getByRole('button', { name: /^(Run|Decline) all$/ }).count()) throw new Error('One command has two sets of answers.')
      await press(tray.getByRole('button', { name: 'Run', exact: true }))
      await open(page)
      await page.getByRole('button', { name: 'npm publish --access public', exact: true }).click()
      await page.getByRole('listitem').filter({ hasText: 'npm publish' }).getByRole('button', { name: 'Stop', exact: true }).click()
      await page.getByRole('status').filter({ hasText: 'npm publish' }).hover()
    },
  },
  /** A running command is moved to the background: the agent stops waiting and it goes on. */
  background: {
    ...at,
    run: async (page) => {
      await open(page)
      await press(paneRun(page))
      await paneRun(page).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'More for npm run dev', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Move to Background' }).click()
      await page.getByRole('tab', { name: /^Background/ }).click()
      await page.getByRole('button', { name: 'More for npm run dev', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Move to Active' }).waitFor()
    },
  },
  /** What the agent typed into a command, folded until asked for. */
  typed: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'npm run dev', exact: true }).click()
      await page.getByRole('button', { name: /The agent typed 2 inputs/ }).click()
      await page.getByText('q', { exact: true }).waitFor()
    },
  },
  /** The tray folds; a saved command takes a key from a press. */
  folded: {
    ...at,
    run: async (page) => {
      const tray = page.getByRole('region', { name: 'Commands for you to run' })
      await tray.getByRole('button', { name: /needs your approval to run/ }).click()
      await tray.getByRole('button', { name: 'Run', exact: true }).waitFor({ state: 'hidden' })
      await open(page)
      await page.getByRole('button', { name: 'Add a command' }).click()
      await page.getByLabel('Name').fill('Tests')
      await page.getByLabel('Command', { exact: true }).fill('npm test')
      await page.getByLabel('Shortcut').press('Control+Alt+KeyR')
      await page.getByRole('button', { name: 'Save' }).click()
      await page.getByRole('button', { name: 'More for Tests' }).click()
      await page.getByRole('menuitem', { name: 'Edit' }).click()
      await page.getByRole('dialog').getByRole('textbox').nth(2).waitFor()
    },
  },
  clean: { world: 'workbench', path: '/session/cs_clean', run: open },
} satisfies Shots
