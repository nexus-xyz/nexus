import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import asked from './asked'
import crew from './crew'
import type { Shots } from './shots'

function choose(key: boolean) {
  return async (page: Page) => {
    await asked.delete.run(page)
    const card = page.getByRole('group', { name: 'Delete “Old notes”?' })
    const button = card.getByRole('button', { name: key ? 'Cancel' : 'Delete session', exact: true })
    assert.ok(await button.isVisible())
    assert.equal(await card.getByText('Delete “Old notes”?', { exact: true }).count(), 1)
    await page.waitForTimeout(700)
    if (key) await button.press('Enter')
    else await button.click()
    await card.waitFor({ state: 'detached' })
  }
}

export default {
  click: { ...asked.delete, run: choose(false) },
  enter: { ...asked.delete, run: choose(true) },
  detail: {
    ...asked.delete,
    run: async (page) => {
      await asked.delete.run(page)
      const box = page.getByRole('region', { name: 'The full request' })
      const fonts = await box.locator('dd').evaluateAll((nodes) => nodes.map((node) => getComputedStyle(node).fontFamily))
      assert.notEqual(fonts[0], fonts.at(-1))
    },
  },
  task: {
    ...asked.start,
    run: async (page) => {
      await asked.start.run(page)
      const box = page.getByRole('region', { name: 'The full request' })
      const label = box.getByText('Task', { exact: true })
      assert.equal((await label.boundingBox())!.x, (await box.locator('dd').last().boundingBox())!.x)
    },
  },
  terminal: {
    ...crew['terminal-run'],
    run: async (page) => {
      await crew['terminal-run'].run(page)
      const box = page.getByRole('region', { name: 'The full request' })
      assert.ok(await box.getByText('Request ID', { exact: true }).isVisible())
      assert.ok(await box.getByText('2 s', { exact: true }).isVisible())
    },
  },
} satisfies Shots
