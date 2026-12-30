import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'workbench', path: '/session/cs_bench' }
const show = (page: Page) => page.getByRole('button', { name: 'Show the side pane' }).click()

const expanded = async (page: Page) => {
  await show(page)
  const pane = page.getByRole('complementary', { name: 'Session tools' })
  await pane.getByRole('button', { name: 'Expand', exact: true }).click()
  await pane.getByRole('button', { name: 'Collapse', exact: true }).waitFor()
  const tab = pane.getByRole('tab', { name: 'Changes' })
  // A narrow window puts its own buttons over the bar. The first tab must still take a press.
  await tab.click({ trial: true })
}

export default {
  expanded: { ...at, run: expanded },
  'expanded-phone': { ...at, size: [390, 844], run: expanded },
  /** A wide pane leaves the page enough room: its title and notices are whole in a 1280 window. */
  wide: {
    ...at,
    size: [1280, 900],
    settings: { paneWidth: 700 },
    run: async (page) => {
      await show(page)
      for (const text of ['Fix the login redirect', 'Project settings are off', '1 command needs your approval to run'])
        await page.getByText(text).first().waitFor()
      const cut = await page.evaluate(() => {
        const words = ['Fix the login redirect', 'Project settings are off', '1 command needs your approval to run']
        return words.flatMap((text) => {
          const el = Array.from(document.querySelectorAll('h1, span')).find((one) => one.textContent?.trim() === text && one.children.length === 0)
          if (!el || el.clientWidth === 0 || el.scrollWidth <= el.clientWidth + 1) return []
          return [{ text, has: el.clientWidth, needs: el.scrollWidth }]
        })
      })
      if (cut.length) throw new Error(`Cut beside a wide pane: ${cut.map(({ text, has, needs }) => `${text} ${has}/${needs}`).join(', ')}`)
    },
  },
  /** A closed pane has its tools in the right-click menu of its button. */
  overview: { ...at, run: async (page) => { await page.getByRole('button', { name: 'Show the side pane' }).click({ button: 'right' }); await page.getByRole('menuitem', { name: /Changes/ }).waitFor() } },
  'overview-narrow': { ...at, size: [700, 800], run: async (page) => { await page.getByRole('button', { name: 'Show the side pane' }).click({ button: 'right' }); await page.getByRole('menuitem', { name: /Files/ }).click(); await page.getByRole('tab', { name: /Files/ }).waitFor() } },
  /** "+" offers what is not a tab yet. */
  add: {
    ...at,
    run: async (page) => {
      await show(page)
      await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
      await page.getByRole('menuitem', { name: /^New terminal/ }).waitFor()
    },
  },
  /** A terminal from "+" is a shell in the panel under the page. */
  'new-terminal': {
    ...at,
    size: [1600, 900],
    settings: { paneWidth: 700 },
    run: async (page) => {
      await show(page)
      await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
      await page.getByRole('menuitem', { name: /^New terminal/ }).click()
      await page.getByRole('region', { name: 'Terminal', exact: true }).getByRole('tab').first().waitFor()
      await page.getByRole('tab', { name: 'Changes', selected: true }).waitFor()
    },
  },
  /** "/status": who the agent runs as, in the tools' place, and the way back. */
  connection: {
    ...at,
    run: async (page) => {
      const box = page.getByRole('textbox', { name: 'Reply to the agent' }).or(page.getByPlaceholder('Reply to the agent'))
      await box.fill('/status')
      await box.press('Escape')
      await box.press('Enter')
      await page.getByRole('heading', { name: /^Connection/ }).waitFor()
      await page.getByRole('button', { name: 'Tools' }).click()
      await page.getByRole('tab', { name: 'Changes' }).waitFor()
      await box.fill('/status')
      await box.press('Escape')
      await box.press('Enter')
      await page.getByText('Now').waitFor()
    },
  },
  /** A tool in a window of its own: the pane says so, and can take it back. */
  elsewhere: {
    ...at,
    run: async (page) => {
      await show(page)
      await page.getByRole('tab', { name: 'Files' }).click()
      const other = await page.context().newPage()
      await other.goto(page.url().replace(/#.*/, '#/window/cs_bench/files'))
      await other.getByText('Files · Fix the login redirect').waitFor()
      await page.getByText("This session's Files is in another window").waitFor()
      // A page here cannot close itself; dev/desktop does the returning.
      await page.getByRole('button', { name: 'Show Files' }).click()
      await other.close({ runBeforeUnload: true })
      await page.getByRole('tree').waitFor()
      const again = await page.context().newPage()
      await again.goto(page.url().replace(/#.*/, '#/window/cs_bench/files'))
      await page.getByRole('button', { name: 'Return Files' }).waitFor()
    },
  },
  /** The pull request in the Agents tab: what is wrong with it, telling the agent, and the watch. */
  pull: {
    ...at,
    size: [1400, 900],
    run: async (page) => {
      await show(page)
      await page.getByRole('tab', { name: /^Agents|^Overview/ }).click()
      const section = page.getByRole('region', { name: 'Pull request' })
      await section.getByText('sam requested changes').waitFor()
      await section.getByRole('button', { name: /passed or skipped/ }).click()
      await section.getByRole('switch', { name: 'Watch this pull request' }).click()
      await section.getByRole('switch', { name: 'Watch this pull request' }).click()
      await section.getByRole('button', { name: 'Send to agent' }).click()
      await page.getByText(/Fix pull request #12/).first().waitFor()
    },
  },
  /** Too narrow for names: icons that say their name. */
  compact: {
    ...at,
    size: [900, 700],
    run: async (page) => {
      await show(page)
      await page.getByRole('tab', { name: 'Changes' }).waitFor()
    },
  },
} satisfies Shots
