import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'crew-many', path: '/session/cs_lead' }
async function open(page: Page, keyboard = false) {
  await page.getByRole('button', { name: /agents? running/ }).click()
  const show = page.getByRole('button', { name: 'Show as a map' })
  if (keyboard) await show.press('Enter')
  else await show.click()
  const map = page.getByRole('group', { name: 'Map of the agents' })
  await map.getByRole('button', { name: /Check route 48/ }).waitFor()
  return map
}

export default {
  keys: {
    ...at,
    run: async (page) => {
      const map = await open(page, true)
      await page.keyboard.press('End')
      const last = map.getByRole('button').last()
      assert.equal(await last.getAttribute('aria-pressed'), 'true')
      const box = (await map.boundingBox())!
      const card = (await last.boundingBox())!
      assert.ok(card.y > box.y && card.y + card.height < box.y + box.height, 'the last agent is outside the map')
      assert.ok(await last.evaluate((node) => node === document.activeElement))
    },
  },
  folded: {
    ...at,
    run: async (page) => {
      const map = await open(page)
      const folded = map.getByRole('button', { name: /1 finished/ })
      await page.getByRole('textbox', { name: 'Find an agent, role or model' }).fill('invitation')
      assert.equal(await folded.evaluate((card) => getComputedStyle(card).opacity), '1')
      assert.notEqual(await map.getByRole('button', { name: /Your session/ }).evaluate((card) => getComputedStyle(card).opacity), '1')
    },
  },
} satisfies Shots
