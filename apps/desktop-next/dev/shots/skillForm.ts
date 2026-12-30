import type { Page } from 'playwright-core'
import pages from './pages'
import type { Shots } from './shots'

const form = {
  path: '/settings?section=skills',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'release-notes', exact: true }).click()
    await page.getByRole('button', { name: /^More for/ }).click()
    await page.getByRole('menuitem', { name: 'Publish as setup…' }).click()
    await page.getByLabel('Address ending').fill('release-guide')
    await page.getByRole('switch', { name: 'List publicly' }).click()
  },
}
async function invalid(page: Page) {
  await form.run(page)
  const dialog = page.getByRole('dialog')
  const ending = dialog.getByLabel('Address ending')
  await ending.fill('Release guide')
  await ending.press('Tab')
  if (await ending.getAttribute('aria-invalid') !== 'true') throw new Error('Publish is disabled without identifying the field')
  await dialog.getByText(/Use lowercase letters/).waitFor()
  await ending.fill('release-guide')
  await dialog.getByRole('button', { name: 'Publish', disabled: false }).waitFor()
  if (await dialog.getByText(/Use lowercase letters/).count()) throw new Error('The hint outlasted the error')
  await ending.fill('release-')
  await ending.press('Tab')
  await dialog.getByText(/Use lowercase letters/).waitFor()
}

async function published(page: Page) {
  await pages['skill-published'].run(page)
  const date = page.getByRole('combobox', { name: 'Version' }).locator('span').first()
  if (await date.evaluate((el) => el.scrollWidth > el.clientWidth)) throw new Error('The version date is clipped')
  const link = page.getByRole('button', { name: 'View on the web' })
  if (await link.evaluate((el) => el.getBoundingClientRect().height > parseFloat(getComputedStyle(el).lineHeight) + 1)) throw new Error('The link wraps')
}

export default {
  wide: form,
  phone: { ...form, size: [390, 844] },
  invalid: { path: form.path, run: invalid },
  'invalid-phone': { path: form.path, size: [390, 844], run: invalid },
  published: { path: form.path, world: 'default@published', run: published },
  'published-phone': { path: form.path, world: 'default@published-phone', size: [390, 844], run: published },
} satisfies Shots
