import type { Shots } from './shots'

export default {
  menu: {
    run: async (page) => {
      await page.getByRole('button', { name: /^Sam Example/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs/ }).waitFor()
    },
  },
  // A switch on its way: the menu marks where it goes and takes no other pick, the avatar turns.
  moving: {
    run: async (page) => {
      await page.evaluate(() => void Object.assign(globalThis, { holdSwitch: true }))
      await page.getByRole('button', { name: /^Sam Example/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs/ }).click()
      await page.getByRole('button', { name: /^Sam Example/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs/, checked: true }).waitFor()
    },
  },
  // Agents of the person work in another organization: its row says how many, and one pick goes there.
  'running-elsewhere': {
    run: async (page) => {
      await page.evaluate(() => void Object.assign(globalThis, { liveRuns: { 'beta-labs': 2, acme: 1 } }))
      await page.getByRole('button', { name: /^Sam Example/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs.*2 running/ }).waitFor()
    },
  },
  // The organization menu of the settings says it beside the role.
  'running-elsewhere-settings': {
    path: '/settings?section=members',
    run: async (page) => {
      await page.evaluate(() => void Object.assign(globalThis, { liveRuns: { 'beta-labs': 2 } }))
      await page.getByRole('button', { name: /^Switch organization/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs.*2 running · Member/ }).waitFor()
    },
  },
  // The switch-account key opens the same menu.
  key: {
    size: [900, 640],
    run: async (page) => {
      await page.keyboard.press('Control+Alt+o')
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs/ }).waitFor()
    },
  },
  palette: {
    run: async (page) => {
      await page.getByRole('button', { name: 'Search', exact: true }).first().click()
      await page.keyboard.type('@')
      await page.getByRole('option', { name: /Beta Labs/ }).waitFor()
    },
  },
} satisfies Shots
