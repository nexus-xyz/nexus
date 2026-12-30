import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const zoom = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const larger = page.getByRole('button', { name: 'Larger', exact: true })
    await larger.click()
    await page.waitForFunction(() => Number(getComputedStyle(document.documentElement).zoom) > 1)
    await larger.scrollIntoViewIfNeeded()
    assert.ok(await page.getByText('Changes the size of everything in the window.').isVisible())
  },
}

const history = {
  world: 'workbench',
  path: '/session/cs_asks',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Decline all' }).click()
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('tab', { name: /^Commands/ }).click()
    await page.getByRole('tab', { name: 'History' }).click()
    await page.getByRole('textbox', { name: 'Search commands' }).fill('git tag')
    await page.getByRole('button', { name: 'Delete declined' }).click()
    const dialog = page.getByRole('dialog')
    await dialog.waitFor()
    assert.ok(await dialog.getByText('Delete 1 declined command?').isVisible())
    assert.ok(await dialog.getByText(/Other commands stay in History/).isVisible())
  },
}

const size: [number, number] = [390, 844]
export default {
  zoom,
  'zoom-phone': { ...zoom, size },
  history,
  'history-phone': { ...history, size },
} satisfies Shots
