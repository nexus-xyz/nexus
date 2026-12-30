import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import changes from './changes'
import type { Shots } from './shots'

async function inset(row: Locator) {
  const ring = await row.evaluate((el) => {
    const style = getComputedStyle(el)
    return [style.outlineStyle, style.outlineWidth, style.outlineOffset, style.outlineColor !== 'rgba(0, 0, 0, 0)']
  })
  assert.deepEqual(ring, ['solid', '2px', '-2px', true])
}

function diff(header: boolean) {
  return {
    ...changes.unified,
    run: async (page: Page) => {
      await changes.unified.run(page)
      const group = page.getByRole('group', { name: /^Changes by line/ })
      const first = group.getByRole('button', { expanded: true }).first()
      await group.focus()
      await page.keyboard.press('Tab')
      if (!header) await page.keyboard.press('Shift+Tab')
      await inset((header ? first : group).and(page.locator(':focus-visible')))
    },
  }
}

const stash = {
  path: '/session/cs_login',
  run: async (page: Page) => {
    await page.getByText('All 48 tests pass.').waitFor()
    const box = page.locator('main textarea:not([inert] *)')
    for (const text of ['Then update the docs', 'Check the wording']) {
      await box.fill(text)
      await box.press('Control+s')
    }
    await box.press('Control+s')
    const list = page.getByRole('list', { name: 'Saved drafts' })
    await list.waitFor()
    await page.keyboard.press('ArrowDown')
    await inset(list.getByRole('listitem').filter({ has: page.locator('[data-row]:focus-visible') }))
  },
}

const size: [number, number] = [390, 844]
export default {
  header: diff(true),
  'header-phone': { ...diff(true), size },
  group: diff(false),
  'group-phone': { ...diff(false), size },
  stash,
  'stash-phone': { ...stash, size },
} satisfies Shots
