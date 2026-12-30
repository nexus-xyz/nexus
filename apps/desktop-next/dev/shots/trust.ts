import type { Shots } from './shots'

export default {
  // A session asks once, in a line over its message box.
  bar: {
    path: '/session/cs_login',
    size: [1050, 640],
    run: async (page) => {
      const button = page.getByRole('button', { name: 'Trust this folder?' })
      await button.waitFor()
      // It fades in.
      await button.evaluate((one) => Promise.all(one.getAnimations().map((each) => each.finished)))
    },
  },
  // Put aside, nothing is answered: a shield in the bar still asks.
  aside: {
    path: '/session/cs_login',
    size: [1050, 640],
    run: async (page) => {
      await page.getByRole('button', { name: 'Not now' }).click()
      await page.locator('main header').getByRole('button', { name: 'Trust this folder?' }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
    },
  },
  question: {
    path: '/session/cs_login',
    size: [1050, 640],
    run: async (page) => {
      await page.getByRole('button', { name: 'Trust this folder?' }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
    },
  },
  trusted: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: 'Trust this folder?' }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
      await page.waitForTimeout(700)
      await page.getByRole('button', { name: 'Trust project' }).click()
      await page.getByText("Trusted. Claude will use this project's settings from your next message.", { exact: true }).waitFor()
      await page.getByRole('button', { name: 'Trust this folder?' }).waitFor({ state: 'detached' })
    },
  },
  // New session asks before the first message in one line that says what is off. A yes takes two presses.
  new: {
    path: '/?project=pr_app',
    run: async (page) => {
      await page.getByText('Off in this project: 3 hooks, 2 pre-approved commands, 1 MCP server').waitFor()
      await page.getByRole('button', { name: 'Review' }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
      await page.waitForTimeout(700)
      await page.getByRole('button', { name: 'Trust project' }).click()
      await page.getByText("Trusted. Claude will use this project's settings from your next message.").waitFor()
    },
  },
  'new-small': { path: '/?project=pr_app', size: [1050, 640], run: async (page) => {
      await page.getByRole('button', { name: 'Review' }).click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
    } },
  // Put aside, New session asks no more, and nothing was answered.
  'new-aside': { path: '/?project=pr_app', run: async (page) => {
      await page.getByRole('button', { name: 'Not now' }).click()
      await page.getByText(/^Off in this project/).waitFor({ state: 'detached' })
    } },
  settings: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('website', { exact: true }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust and memory…' }).click()
      await page.getByRole('switch', { name: 'Trust this folder' }).waitFor()
    },
  },
} satisfies Shots
