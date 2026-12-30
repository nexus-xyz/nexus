import { strict as assert } from 'node:assert'
import type { Locator, Page } from 'playwright-core'
import { type Shots, shownKey } from './shots'

// Every place that can allow something: a press on its way allows nothing.

const wants = (page: Page | Locator) => page.getByRole('group', { name: /wants to run a command/ })
/** A mouse press in this moment, with no wait for the button to rest. */
const press = (button: Locator) => button.evaluate((one) => one.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })))
const ask = async (page: Page, text: string) => {
  await page.locator('main textarea:not([inert] *), textarea').first().fill(text)
  await page.locator('main textarea:not([inert] *), textarea').first().press('Enter')
}

export default {
  // Ask Nexus comes up on its shortcut, under the pointer, with a request that was there before.
  'ask-nexus': {
    world: 'workbench',
    size: [480, 600],
    path: '/session/cs_bench',
    run: async (page) => {
      const key = await shownKey(page, 'cs_bench')
      await page.goto(`${new URL(page.url()).origin}/?surface=panel&world=workbench`)
      await page.locator('textarea').waitFor()
      await page.evaluate((key) => {
        localStorage.setItem(key, '"cs_bench"')
        window.dispatchEvent(new StorageEvent('storage', { key }))
      }, key)
      await page.getByRole('button', { name: 'Move here' }).click()
      await page.getByRole('log').waitFor()
      await ask(page, 'ask permission')
      await wants(page).waitFor()
      const allow = wants(page).getByRole('button', { name: /^Allow(?! for| always)/ })
      await page.waitForTimeout(800)
      await allow.evaluate((one) => {
        window.dispatchEvent(new Event('focus'))
        one.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
      })
      await page.waitForTimeout(400)
      assert.equal(await wants(page).count(), 1, 'a press as the window came up allowed it')
      await page.waitForTimeout(200)
      await press(allow)
      await wants(page).waitFor({ state: 'detached' })
    },
  },
  // The answered row gets small, and the next one moves up under the same double click.
  'next-row': {
    path: '/session/cs_images',
    run: async (page) => {
      await ask(page, 'two requests')
      const allow = page.getByRole('log').getByRole('button', { name: 'Allow', exact: true })
      await allow.nth(1).waitFor()
      await page.waitForTimeout(800)
      const at = (await allow.first().boundingBox())!
      await page.mouse.dblclick(at.x + at.width / 2, at.y + at.height / 2, { delay: 60 })
      await page.waitForFunction(() => Array.from(document.querySelectorAll('[role=log] button')).filter((one) => one.textContent === 'Allow').length < 2)
      await page.waitForTimeout(700)
      assert.equal(await allow.count(), 1, 'one double click allowed two commands')
    },
  },
} satisfies Shots
