import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function open(page: Page) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  const tree = page.getByRole('tree', { name: 'Files' })
  await tree.getByRole('treeitem').first().waitFor()
  return tree
}
const tree = {
  world: 'tall-tree',
  path: '/session/cs_files',
  run: async (page: Page) => {
    const files = await open(page)
    await files.evaluate((box) => box.scrollTo(0, box.scrollHeight))
    await files.getByRole('treeitem', { name: /^file-149/ }).waitFor()
    const stop = files.locator('[role=treeitem][tabindex="0"]')
    assert.equal(await stop.count(), 1)
    const index = Number(await stop.getAttribute('data-index'))
    await stop.focus()
    await page.keyboard.press('ArrowDown')
    await files.locator(`[data-index="${index + 1}"]:focus`).waitFor()
  },
}
const blame = {
  world: 'tall-tree',
  path: '/session/cs_files',
  run: async (page: Page) => {
    const files = await open(page)
    await files.getByRole('treeitem', { name: /^file-000/ }).click()
    await page.locator('.cm-line').first().click()
    await page.locator('[data-blame]').getByText(/Sam Example/).waitFor()
    assert.equal(await page.getByLabel('Show blame').count(), 0)
  },
}
const size: [number, number] = [390, 844]
export default { tree, 'tree-phone': { ...tree, size }, blame, 'blame-phone': { ...blame, size } } satisfies Shots
