import type { Shots } from './shots'

const row = 'Make the images smaller'

export default {
  snooze: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: new RegExp(`^${row}`) }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Snooze…/ }).click()
      await page.getByRole('button', { name: /^Until next week/ }).waitFor()
      await page.getByRole('textbox', { name: 'Custom time' }).or(page.getByLabel('Custom time')).first().fill('2001-01-01T10:00')
      await page.getByRole('button', { name: 'Snooze', exact: true }).click()
      await page.getByText('Pick a time later than now.').waitFor()
    },
  },
  snoozed: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: new RegExp(`^${row}`) }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Snooze…/ }).click()
      await page.getByRole('button', { name: /^Until next week/ }).click()
      await page.getByRole('button', { name: /^Snoozed/ }).click()
      await page.getByRole('button', { name: new RegExp(`^${row}`) }).getByText(/\d:\d\d [AP]M/).waitFor()
    },
  },
  dropped: {
    path: '/session/cs_login',
    run: async (page) => {
      // Onto "Snoozed", which is there while a session is in the air.
      const source = page.getByRole('button', { name: new RegExp(`^${row}`) })
      const data = await page.evaluateHandle(() => new DataTransfer())
      await source.dispatchEvent('dragstart', { dataTransfer: data })
      const target = page.getByRole('button', { name: /^Snoozed/ })
      await target.dispatchEvent('dragover', { dataTransfer: data })
      await target.dispatchEvent('drop', { dataTransfer: data })
      await page.getByText(`Snoozed “${row}” until`).first().waitFor()
      await page.getByRole('button', { name: 'Undo' }).waitFor()
    },
  },
  filter: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      // The message box takes the focus: a "/" typed there is text.
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
      await page.keyboard.press('/')
      await page.getByRole('textbox', { name: 'Find a session' }).fill('dependencies')
      await page.getByRole('button', { name: /^Update the dependencies/ }).waitFor()
    },
  },
} satisfies Shots
