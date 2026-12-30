import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import picker from './picker'
import plans from './plans'
import key from './plan-then-key'
import type { Shots } from './shots'

const budget = {
  ...picker.nexus,
  run: async (page: Page) => {
    await picker.nexus.run(page)
    const amount = page.getByText(/used of your \$100/)
    await amount.waitFor()
    assert.match(await amount.innerText(), /Used up until \w+ \d+/)
    const tab = page.getByRole('tab', { name: /^Nexus.*Used up/ })
    await tab.locator('.opacity-45').waitFor()
    await page.getByRole('tab', { name: /personal\.dev/ }).first().click()
    assert.equal(await amount.count(), 0)
    await tab.click()
    await amount.waitFor()
  },
}
const plan = {
  ...picker.sixWeekOut,
  run: async (page: Page) => {
    await picker.sixWeekOut.run(page)
    const about = page.getByText(/ChatGPT Business.*Used up/)
    await about.waitFor()
    assert.match(await about.innerText(), /Used up until /)
  },
}
const own = {
  ...key.picker,
  run: async (page: Page) => {
    await key.picker.run(page)
    const name = page.getByText("Your organization's key", { exact: true })
    assert.ok(await name.evaluate((el) => el.scrollWidth <= el.clientWidth), 'The key name is cut off')
    assert.doesNotMatch(await name.locator('..').innerText(), /Used up/)
  },
}
const cloud = {
  ...plans.offer,
  run: async (page: Page) => {
    await plans.offer.run(page)
    const amount = page.getByText(/used of your \$100/)
    await amount.waitFor()
    assert.match(await amount.innerText(), /Used up until /)
  },
}
const size: [number, number] = [390, 844]
export default {
  budget, 'budget-phone': { ...budget, size },
  plan, 'plan-phone': { ...plan, size },
  own, 'own-phone': { ...own, size },
  cloud, 'cloud-phone': { ...cloud, size },
} satisfies Shots
