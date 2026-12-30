import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import picker from './picker'
import plans from './plans'
import type { Shots } from './shots'

const name = {
  ...picker.sixSearch,
  run: async (page: Page) => {
    await picker.sixSearch.run(page)
    const row = page.getByRole('option').filter({ hasText: 'di.with.a.long.name@studio-somewhere.dev' }).first()
    const model = row.getByText(/^Opus /).last()
    assert.ok(await model.evaluate((el) => el.scrollWidth <= el.clientWidth), 'The model name is cut off')
  },
}
const locked = {
  ...picker.keeps,
  run: async (page: Page) => {
    await picker.keeps.run(page)
    const options = page.getByRole('option', { disabled: true })
    assert.ok(await options.count())
    assert.equal(await options.getByText(/^[1-9]$/).count(), 0)
  },
}
const empty = {
  ...plans.noKeyModels,
  run: async (page: Page) => {
    await plans.noKeyModels.run(page)
    await page.getByRole('tab', { name: /Connect your Claude plan/ }).waitFor()
    assert.ok(await page.getByText(/Connect your own plan/).isVisible())
  },
}
const size: [number, number] = [390, 844]
export default {
  name, 'name-phone': { ...name, size },
  locked, 'locked-phone': { ...locked, size },
  empty, 'empty-phone': { ...empty, size },
} satisfies Shots
