import type { Shots } from './shots'

const at = { world: 'workbench', path: '/session/cs_bench' }

export default {
  /** A click in a tool pauses following and offers to go on. */
  maximized: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByRole('button', { name: 'Expand', exact: true }).click()
      await page.getByRole('button', { name: 'Collapse' }).waitFor()
      await page.keyboard.press('Control+Alt+1')
      await page.getByText('4 files', { exact: true }).waitFor()
    },
  },
  /** The agent edits a file: the pane goes from Files to Changes by itself. */
  follows: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.keyboard.press('Control+Alt+2')
      await page.getByRole('tree', { name: 'Files' }).waitFor()
      await page.getByRole('textbox', { name: /Reply to the agent/ }).fill('tidy the settings')
      await page.keyboard.press('Enter')
      await page.getByRole('tab', { name: 'Changes', selected: true }).waitFor()
    },
  },
  /** A click in the pane holds it there, with a way back to the agent. */
  paused: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByRole('textbox', { name: /Reply to the agent/ }).fill('tidy the settings')
      await page.keyboard.press('Enter')
      const resume = page.getByRole('button', { name: /Resume following · \d+ new/ })
      await resume.waitFor()
      await page.getByRole('tab', { name: 'Files', selected: true }).waitFor()
    },
  },
  /** A file named in an answer opens in Files, at its line. */
  link: {
    ...at,
    run: async (page) => {
      await page.getByRole('textbox', { name: /Reply to the agent/ }).fill('show me the links')
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'the login handler' }).click()
      await page.locator('.cm-content', { hasText: 'redirect' }).waitFor()
      await page.getByRole('button', { name: 'README.md', exact: true }).waitFor()
      await page.getByRole('button', { name: 'the guide' }).click()
      await page.getByRole('dialog', { name: 'Open this link?' }).waitFor()
    },
  },
  collapsed: {
    ...at,
    size: [900, 700],
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('button', { name: 'Expand', exact: true }).click()
      await page.getByRole('button', { name: 'Collapse' }).focus()
      await page.keyboard.press('Escape')
      await page.getByRole('button', { name: 'Expand', exact: true }).waitFor()
    },
  },
  /** A tool in a window of its own (desktop only; a browser shows the same view). */
  window: { world: 'workbench', path: '/window/cs_bench/files', run: async (page) => { await page.getByRole('tree', { name: 'Files' }).waitFor() } },
} satisfies Shots
