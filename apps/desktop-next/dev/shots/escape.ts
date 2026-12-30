import assert from 'node:assert/strict'
import type { Shots } from './shots'

export default {
  find: {
    path: '/session/cs_dark',
    run: async (page) => {
      const stop = page.getByRole('button', { name: 'Stop', exact: true })
      await stop.waitFor()
      await page.keyboard.press('Control+f')
      const scope = page.getByRole('button', { name: 'Where to find' })
      await scope.click()
      await page.getByRole('menu').waitFor()
      await page.keyboard.press('Escape')
      await page.getByRole('menu').waitFor({ state: 'detached' })
      assert.ok(await scope.isVisible())
      const field = page.getByRole('textbox', { name: 'Find in this session' })
      await field.press('Tab')
      assert.equal(await page.locator(':focus').getAttribute('aria-label'), 'Match case')
      await page.keyboard.press('Escape')
      await field.waitFor({ state: 'detached' })
      assert.ok(await stop.isEnabled())
    },
  },
  map: {
    world: 'crew-running',
    path: '/session/cs_lead',
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      await page.getByRole('button', { name: 'Show as a map' }).press('Enter')
      const back = page.getByRole('button', { name: 'Back to Agents' })
      const search = page.getByRole('textbox', { name: 'Find an agent, role or model' })
      await search.press('Escape')
      assert.ok(await back.isVisible())
      await back.press('Escape')
      await page.getByRole('tree', { name: 'Agents' }).waitFor()
      assert.ok(await page.locator('[data-bottom-bar] button[aria-label="Stop"]').isEnabled())
    },
  },
  navigation: {
    world: 'crew-running',
    path: '/session/cs_lead',
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      await page.getByRole('button', { name: 'Show as a map' }).press('Enter')
      const map = page.getByRole('group', { name: 'Map of the agents' })
      await map.waitFor()
      assert.equal(await map.locator('[data-node]:focus').count(), 1)
      await page.keyboard.press('ArrowDown')
      const picked = await map.locator(':focus').getAttribute('data-node')
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'Back to Agents' }).press('Escape')
      await map.waitFor()
      assert.equal(await map.locator(':focus').getAttribute('data-node'), picked)
      await page.keyboard.press('Escape')
      await page.getByRole('tree', { name: 'Agents' }).waitFor()
      assert.equal(await page.locator(':focus').getAttribute('data-node'), picked)
    },
  },
  bot: {
    world: 'bots-talk',
    path: '/bot/bot_shepherd?tab=chat',
    run: async (page) => {
      const stop = page.getByRole('button', { name: 'Stop', exact: true })
      await stop.waitFor()
      const field = page.getByRole('textbox', { name: 'Message Shepherd' })
      await field.fill(' ')
      await field.press('Escape')
      assert.ok(await stop.isEnabled())
      assert.equal(await field.inputValue(), ' ')
      await field.fill('')
      await field.press('Escape')
      await stop.waitFor({ state: 'detached' })
    },
  },
} satisfies Shots
