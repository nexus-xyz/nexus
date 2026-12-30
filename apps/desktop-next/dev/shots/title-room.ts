import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const size: [number, number] = [390, 844]

async function readable(page: Page) {
  const title = page.locator('header h1')
  await page.getByRole('button', { name: 'Session options' }).waitFor()
  await title.waitFor()
  assert.ok(await title.evaluate((node) => node.scrollWidth <= node.clientWidth), 'the session title is cut off')
  await title.click({ trial: true })
}

export default {
  asleep: { world: 'machines-slept', path: '/session/cs_deploy', size, run: readable },
  limit: { world: 'over-limit', path: '/session/cs_off_cloud', size, run: readable },
  child: {
    world: 'conversation',
    path: '/session/cs_child',
    size,
    run: async (page) => {
      await readable(page)
      await page.locator('header').getByRole('button', { name: 'Release the site', exact: true }).click({ trial: true })
    },
  },
  terminal: {
    world: 'workbench',
    path: '/session/cs_bench',
    size,
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the terminal' }).click()
      await page.getByRole('tabpanel', { name: 'Terminal 1' }).waitFor()
      await readable(page)
    },
  },
} satisfies Shots
