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
  // The answered line goes away, and the next one comes up under the same double click.
  'next-line': {
    path: '/session/cs_images',
    run: async (page) => {
      await ask(page, 'two requests')
      const lines = page.getByRole('group', { name: '2 commands need permission' })
      await lines.waitFor()
      await wants(page).waitFor()
      // Both closed: each line has its own Allow.
      await lines.getByRole('button', { expanded: true }).click()
      const open = page.getByRole('button', { expanded: true }).filter({ hasText: /git push|npm publish/ })
      if (await open.count()) await open.click()
      const allow = page.getByRole('button', { name: 'Allow', exact: true })
      await page.waitForFunction(() => Array.from(document.querySelectorAll('button')).filter((one) => one.textContent === 'Allow').length === 2)
      await page.waitForTimeout(800)
      await page.evaluate(() => {
        const watch = new MutationObserver(() => {
          const left = Array.from(document.querySelectorAll('button')).filter((one) => one.textContent === 'Allow')
          if (left.length !== 1 || document.body.innerText.includes('Sending…')) return
          watch.disconnect()
          document.body.dataset.pressed = 'yes'
          left[0]!.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 }))
        })
        watch.observe(document.body, { subtree: true, childList: true, characterData: true })
      })
      await press(allow.first())
      await page.locator('body[data-pressed=yes]').waitFor()
      await page.waitForTimeout(300)
      assert.equal(await page.getByRole('button', { name: 'Allow', exact: true }).count(), 1, 'one double click allowed two commands')
    },
  },
} satisfies Shots
