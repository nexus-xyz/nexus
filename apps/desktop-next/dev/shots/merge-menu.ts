import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import pulls from './pulls'
import type { Shots } from './shots'

const at = pulls['cloud-how']
function check(key: boolean) {
  return async (page: Page) => {
    const button = page.getByRole('button', { name: 'Other ways to merge', includeHidden: true })
    if (key) {
      await button.press('Enter')
      await page.getByRole('menuitemcheckbox', { name: /^Merge/ }).press('Enter')
      await button.press('Enter')
      await page.getByRole('menuitemcheckbox', { name: /^Merge/, checked: true }).waitFor()
    } else await at.run(page)
    await page.getByRole('menu').evaluate(async (el) => Promise.all(el.getAnimations().map((animation) => animation.finished.then(() => true))))
    const trigger = (await button.boundingBox())!
    const menu = (await page.getByRole('menu').boundingBox())!
    assert.ok(menu.y >= trigger.y + trigger.height, 'the menu covers the merge line')
    const width = page.viewportSize()!.width
    assert.ok(menu.x >= 0 && menu.x + menu.width <= width)
    if (trigger.x + menu.width <= width) assert.ok(menu.x >= trigger.x, 'the menu spills toward the sidebar')
  }
}

export default {
  click: { ...at, run: check(false) },
  enter: { ...at, run: check(true) },
} satisfies Shots
