import type { Locator, Page } from 'playwright-core'
import apps from './apps'
import bots from './bots'
import nexus from './nexus'
import type { Shots } from './shots'

async function compact(field: Locator, dollars = false) {
  await field.scrollIntoViewIfNeeded()
  const { width, wrapper } = await field.evaluate((input) => ({
    width: input.getBoundingClientRect().width,
    wrapper: input.parentElement!.getBoundingClientRect().width,
  }))
  if (width !== 96 || (dollars && wrapper !== width)) throw new Error(`Short field takes ${width}px, wrapper ${wrapper}px`)
}

const cap = {
  ...apps.paused,
  run: async (page: Page) => {
    await apps.paused.run(page)
    await compact(page.getByRole('textbox', { name: 'Monthly cap in dollars' }), true)
  },
}
const purchase = {
  ...nexus.permissions,
  run: (page: Page) => compact(page.getByRole('textbox', { name: 'Limit for one purchase, in dollars' }), true),
}
const hook = {
  path: '/settings?section=hooks',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Add hook' }).click()
    await compact(page.getByRole('textbox', { name: 'Time limit in seconds' }))
  },
}
const monthly = {
  ...bots.schedule,
  run: async (page: Page) => {
    await bots.schedule.run(page)
    await page.getByRole('radio', { name: 'Monthly' }).or(page.getByRole('tab', { name: 'Monthly' })).first().click()
    await compact(page.getByRole('textbox', { name: 'At', exact: true }))
    await compact(page.getByRole('spinbutton', { name: 'Day of the month' }))
  },
}

const size: [number, number] = [390, 844]
export default {
  cap,
  purchase,
  hook,
  monthly,
  'cap-phone': { ...cap, size },
  'purchase-phone': { ...purchase, size },
  'hook-phone': { ...hook, size },
  'monthly-phone': { ...monthly, size },
} satisfies Shots
