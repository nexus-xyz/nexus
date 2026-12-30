import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import approvals from './approvals'
import composer from './composer'
import type { Shots } from './shots'

const request = (page: Page) => page.getByRole('region', { name: 'The full request' })

const copy = (key: boolean) => async (page: Page) => {
  await composer.permission.run(page)
  const button = page.getByRole('button', { name: 'Copy the request' })
  await button.waitFor()
  const text = request(page).locator('pre')
  const left = (await button.boundingBox())!.x
  const box = (await text.boundingBox())!
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  if (key) await button.press('Enter')
  else await button.click()
  await page.getByRole('button', { name: 'Copied' }).waitFor()
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), await text.innerText())
  assert.ok(box.x + box.width <= left, 'leave room beside the command for Copy')
}

export default {
  click: { ...composer.permission, run: copy(false) },
  enter: { ...composer.permission, size: [390, 844], run: copy(true) },
  choices: {
    ...composer.permission,
    size: [760, 800],
    run: async (page) => {
      await composer.permission.run(page)
      const allow = page.getByRole('button', { name: /^Allow(?! for)/ })
      await allow.waitFor()
      const deny = page.getByRole('button', { name: 'Deny', exact: true })
      assert.equal((await deny.boundingBox())!.y, (await allow.boundingBox())!.y)
    },
  },
  menu: {
    ...approvals.always,
    run: async (page) => {
      await approvals.always.run(page)
      const box = (await page.locator('[data-request]').boundingBox())!
      const menu = (await page.getByRole('menu').boundingBox())!
      assert.ok(menu.y >= box.y + box.height, 'the menu should leave the request readable')
    },
  },
} satisfies Shots
