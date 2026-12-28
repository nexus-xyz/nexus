import type { Shots } from './shots'

export default {
  menu: {
    run: async (page) => {
      await page.getByRole('button', { name: /^Sam Example/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta Labs/ }).waitFor()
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
