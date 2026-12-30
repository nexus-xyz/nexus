import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import commands from './commands'
import schedules from './schedules'
import type { Shots } from './shots'

const size = (field: Locator) => field.evaluate((el) => parseFloat(getComputedStyle(el).fontSize))

// Small text in a field can make mobile Safari zoom the page when it takes focus.
async function check(page: Page, ...fields: Locator[]) {
  for (const field of fields) assert.equal(await size(field), 13, `Mouse text changed in ${field}`)
  const screen = await page.context().newCDPSession(page)
  await screen.send('Emulation.setTouchEmulationEnabled', { enabled: true })
  await page.waitForFunction(() => matchMedia('(pointer: coarse)').matches)
  for (const field of fields) {
    await field.focus()
    assert.ok((await size(field)) >= 16, `Small touch text in ${field}`)
  }
}

const form = {
  ...schedules.form,
  run: async (page: Page) => {
    await schedules.form.run(page)
    const sheet = page.getByRole('dialog')
    const time = sheet.getByRole('textbox', { name: 'Time', exact: true })
    await check(page, sheet.getByRole('textbox', { name: /^Message/ }), time)
    assert.ok(await time.evaluate((el) => el.scrollWidth <= el.clientWidth), 'The time no longer fits')
  },
}

const search = {
  ...commands.active,
  run: async (page: Page) => {
    await commands.active.run(page)
    await check(page, page.getByRole('textbox', { name: 'Search commands' }))
  },
}

export default {
  form,
  'form-phone': { ...form, size: [390, 844] },
  search,
  'search-phone': { ...search, size: [390, 844] },
} satisfies Shots
