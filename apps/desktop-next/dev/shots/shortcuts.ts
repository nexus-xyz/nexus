import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=shortcuts'

async function add(page: Page) {
  const button = page.getByRole('button', { name: /^Change the shortcut of/ }).filter({ hasText: 'Add' }).first()
  await button.click()
  const recording = page.getByRole('button').filter({ hasText: 'Press keys' })
  if (!(await recording.evaluate((el) => el === document.activeElement))) throw new Error('Add moved the row and lost focus')
  await page.getByLabel('Search shortcuts').click()
  await recording.waitFor({ state: 'hidden' })
  await button.click()
}

async function record(page: Page) {
  const row = page.locator('[data-anchor="session.new"]')
  const change = row.getByRole('button', { name: /^Change the shortcut of New session/ })
  const before = await change.getAttribute('aria-label')
  await change.click()
  if (!before?.includes('Alt N')) throw new Error('The current keys are missing')
  if (await row.getByRole('button', { name: 'Clear' }).count()) throw new Error('Clear can remove the shortcut while recording')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: before, exact: true }).click()
  await page.getByRole('button', { name: /New session, press keys/i }).waitFor()
}

async function sheet(page: Page) {
  await page.getByRole('button', { name: 'Show sidebar' }).or(page.getByRole('tab', { name: 'Work', exact: true })).first().waitFor()
  await page.keyboard.press('Alt+/')
  const dialog = page.getByRole('dialog')
  const last = dialog.locator('section').last()
  await last.waitFor()
  if (await last.evaluate((el) => el.parentElement!.scrollWidth > el.parentElement!.clientWidth)) throw new Error('The last shortcut group is clipped')
  await last.scrollIntoViewIfNeeded()
}

async function cancel(page: Page) {
  const button = page.getByRole('button', { name: /^Change the shortcut of New session/ })
  const error = page.getByRole('alert').filter({ hasText: 'so the shortcut' })
  for (const escape of [true, false]) {
    await button.click()
    await page.keyboard.press('a')
    await error.waitFor()
    if (escape) await page.keyboard.press('Escape')
    else await page.getByLabel('Search shortcuts').click()
    if (await error.isVisible()) throw new Error('An error stayed after recording stopped')
  }
}

export default {
  cancel: { path, run: cancel },
  'cancel-phone': { path, size: [390, 844], run: cancel },
  add: { path, run: add },
  'add-phone': { path, size: [390, 844], run: add },
  record: { path, run: record },
  'record-phone': { path, size: [390, 844], run: record },
  sheet: { world: 'channels', size: [1280, 600], run: sheet },
  'sheet-phone': { world: 'channels', size: [390, 844], run: sheet },
} satisfies Shots
