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
  // A Gateway project whose folder has no settings to ask about: its menu still trusts it, so its sessions may start others.
  menu: {
    world: 'joined-folder',
    run: async (page) => {
      await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
      await page.getByText('docs', { exact: true }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust project' }).waitFor()
    },
  },
  'menu-trusted': {
    world: 'joined-folder',
    run: async (page) => {
      await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
      const docs = page.getByText('docs', { exact: true }).first()
      await docs.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust project' }).click()
      await page.getByText('Trusted. Sessions in this project can start other sessions', { exact: false }).waitFor()
      await docs.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust and memory…' }).click()
      // The folder that holds both repositories is the one trusted.
      const trusted = page.getByRole('switch', { name: 'Trust this folder' })
      await trusted.waitFor()
      if ((await trusted.getAttribute('aria-checked')) !== 'true') throw new Error('The folder is not trusted.')
      await page.keyboard.press('Escape')
      await docs.click({ button: 'right' })
      // Trusted, it offers the way back instead.
      await page.getByRole('menuitem', { name: 'Untrust project' }).waitFor()
      if (await page.getByRole('menuitem', { name: 'Trust project', exact: true }).count()) throw new Error('The menu still offers Trust project.')
    },
  },
  'menu-untrust': {
    world: 'joined-folder',
    run: async (page) => {
      await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
      const docs = page.getByText('docs', { exact: true }).first()
      await docs.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust project', exact: true }).click()
      await page.getByText('Trusted. Sessions in this project can start other sessions', { exact: false }).waitFor()
      await docs.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Untrust project' }).click()
      await page.getByText("Untrusted. Sessions in this project can't start other sessions", { exact: false }).waitFor()
      await docs.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust project', exact: true }).waitFor()
    },
  },
  settings: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('website', { exact: true }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Trust and memory…' }).click()
      await page.getByRole('switch', { name: 'Trust this folder' }).waitFor()
    },
  },
} satisfies Shots
