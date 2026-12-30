import { strict as assert } from 'node:assert'
import { onBrowser } from './browser'
import type { Checks } from './lab'

export const tabs: Checks = {
  'browser: click the left edge of a tab to select it': onBrowser(async ({ page }) => {
    const pages = page.getByRole('tablist', { name: 'Pages' })
    const shop = pages.getByRole('tab', { name: 'Test shop' })
    await shop.waitFor()
    await page.getByRole('button', { name: 'New tab', exact: true }).click()
    await pages.getByRole('tab', { name: 'New tab', selected: true }).waitFor()
    const strip = await shop.locator('..').boundingBox()
    assert.ok(strip)
    await page.mouse.click(strip.x + 3, strip.y + 3)
    await pages.getByRole('tab', { name: 'Test shop', selected: true }).waitFor()
    await page.getByRole('button', { name: 'Close Test shop' }).click()
    await shop.waitFor({ state: 'detached' })
  }),
}
