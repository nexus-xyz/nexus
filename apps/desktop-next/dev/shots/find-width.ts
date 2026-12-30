import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'workbench', path: '/session/cs_bench' }

async function find(page: Page) {
  const log = page.getByRole('log', { name: 'Transcript' })
  await log.waitFor()
  await page.keyboard.press('Control+f')
  const field = page.getByRole('textbox', { name: 'Find in this session' })
  await field.fill('login')
  const bar = page.getByRole('search').filter({ has: field })
  await bar.getByRole('button', { name: 'Where to find' }).click()
  await page.getByText('Messages and answers', { exact: true }).click()
  await page.getByRole('menu').waitFor({ state: 'detached' })
  const column = (await log.boundingBox())!
  const box = (await bar.boundingBox())!
  assert.ok(box.x >= column.x && box.x + box.width <= column.x + column.width, `Find starts at ${box.x} in a column starting at ${column.x}`)
  assert.ok(await bar.evaluate((node) => node.scrollWidth <= node.clientWidth))
  if (column.width > 600) {
    const close = (await bar.getByRole('button', { name: 'Close', exact: true }).boundingBox())!
    assert.ok(Math.abs(close.y - (await field.boundingBox())!.y) < 5)
  }
}

export default {
  wide: { ...at, run: find },
  phone: { ...at, size: [390, 844], run: find },
  editor: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Open the editor' }).click()
      const edge = page.getByRole('separator', { name: 'Resize the session' })
      for (let i = 0; i < 12; i++) await edge.press('ArrowRight')
      await find(page)
    },
  },
} satisfies Shots
