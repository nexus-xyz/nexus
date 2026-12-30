import { strict as assert } from 'node:assert'
import { onBrowser } from './browser'
import { type Checks, until } from './lab'

export const tabs: Checks = {
  'browser: Delete returns focus to the selected tool': onBrowser(async ({ page }) => {
    await page.keyboard.press('Control+Shift+B')
    const pane = page.getByRole('complementary', { name: 'Session tools' })
    const browser = pane.getByRole('tab', { name: 'Browser', exact: true })
    await browser.focus()
    await page.keyboard.press('Delete')
    await browser.waitFor({ state: 'detached' })
    const selected = pane.getByRole('tab', { selected: true }).first()
    await until(async () => assert.ok(await selected.evaluate((el) => el === document.activeElement)))
  }, null),
  'browser: the start page fits a short pane': onBrowser(async ({ page, app }) => {
    await page.keyboard.press('Control+Shift+B')
    const title = page.getByText('Open a page', { exact: true })
    await title.waitFor()
    await app.evaluate(({ BrowserWindow }) => {
      const win = BrowserWindow.getAllWindows()[0]!
      win.setMinimumSize(300, 160)
      win.setContentSize(1280, 182)
    })
    await page.waitForFunction(() => innerHeight < 200)
    assert.ok(await title.evaluate((el) => {
      const box = el.closest('.overflow-y-auto')!
      return box.scrollHeight > box.clientHeight && box.firstElementChild!.getBoundingClientRect().top >= box.getBoundingClientRect().top
    }))
  }, null),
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
