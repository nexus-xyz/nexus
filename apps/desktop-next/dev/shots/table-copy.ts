import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'odd', path: '/session/cs_prose' }

async function table(page: Page) {
  const wrapper = page.locator('[data-streamdown="table-wrapper"]')
  const copy = wrapper.getByTitle('Copy table', { exact: true })
  await copy.scrollIntoViewIfNeeded()
  return { wrapper, copy }
}

export default {
  header: {
    ...at,
    size: [760, 900],
    run: async (page) => {
      const { wrapper, copy } = await table(page)
      await copy.focus()
      const button = (await copy.boundingBox())!
      const head = (await wrapper.getByRole('columnheader').first().boundingBox())!
      assert.ok(button.y + button.height <= head.y, 'Copy overlaps the column headers')
    },
  },
  formats: {
    ...at,
    run: async (page) => {
      const { wrapper, copy } = await table(page)
      await copy.click()
      const formats = wrapper.getByRole('button', { name: /^(Markdown|CSV|TSV)$/ })
      await formats.first().waitFor()
      assert.equal(await formats.count(), 3)
      assert.ok(await formats.evaluateAll((buttons) => buttons.every((button) => button.clientWidth === button.parentElement!.clientWidth)), 'the format names do not fit')
    },
  },
} satisfies Shots
