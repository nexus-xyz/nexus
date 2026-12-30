import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const find = async (page: Page, text: string) => {
  await page.getByRole('main').first().waitFor()
  await page.keyboard.press('Control+k')
  await page.getByRole('combobox', { name: 'Search or jump to' }).fill(text)
  return page.getByRole('dialog')
}
const fits = async (page: Page) => {
  const footer = page.getByRole('dialog').locator('p').filter({ hasText: 'Shortcuts' })
  assert.ok(await footer.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight), 'Palette hints do not fit')
}
const orgs = async (page: Page) => {
  const dialog = await find(page, '@')
  await dialog.getByRole('option', { name: /Beta Labs/ }).waitFor()
  await fits(page)
  assert.ok(await dialog.getByRole('listbox').getByText('Organizations', { exact: true }).isVisible())
  assert.match(await dialog.locator('p').filter({ hasText: 'Shortcuts' }).innerText(), /Organizations/)
}
const found = async (page: Page) => {
  const dialog = await find(page, 'la')
  await dialog.getByRole('option', { name: /Launch checklist/ }).waitFor()
  await fits(page)
}
const theme = async (page: Page) => {
  const dialog = await find(page, '/theme')
  await dialog.getByRole('option', { name: /Appearance|Theme/ }).first().waitFor()
  assert.match(await dialog.getByRole('option', { selected: true }).innerText(), /Appearance|Theme/)
}
const size: [number, number] = [390, 844]
export default {
  orgs: { run: orgs }, 'orgs-phone': { size, run: orgs },
  found: { run: found }, 'found-phone': { size, run: found },
  theme: { run: theme }, 'theme-phone': { size, run: theme },
} satisfies Shots
