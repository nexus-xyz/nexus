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
  // New session asks before the first message, and says what a yes turns on.
  new: {
    path: '/',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'docs' }).click()
      await page.getByRole('menuitem', { name: /website/ }).or(page.getByRole('option', { name: /website/ })).or(page.getByRole('menuitemcheckbox', { name: /website/ })).first().click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
      await page.waitForTimeout(700)
      await page.getByRole('button', { name: 'Trust project' }).click()
      await page.getByText("Trusted. Claude will use this project's settings from your next message.").waitFor()
    },
  },
  'new-small': { path: '/', size: [1050, 640], run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'docs' }).click()
      await page.getByRole('menuitem', { name: /website/ }).or(page.getByRole('option', { name: /website/ })).or(page.getByRole('menuitemcheckbox', { name: /website/ })).first().click()
      await page.getByRole('group', { name: "Trust this project's Claude settings?" }).waitFor()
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
