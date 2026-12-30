import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/session/cs_login'

async function inside(control: Locator) {
  await control.waitFor()
  const clipped = await control.evaluate((el) => {
    const { left, right, top, bottom } = el.parentElement!.getBoundingClientRect()
    return left < 0 || right > innerWidth || top < 0 || bottom > innerHeight
  })
  if (clipped) throw new Error('Part of the selection menu is outside the window')
}

async function select(page: Page) {
  await page.getByText('All 48 tests pass.').waitFor()
  const answer = page.locator('[data-answer] p').filter({ hasText: 'All 48 tests pass' })
  await answer.dblclick({ position: { x: 8, y: 8 } })
  return page.getByRole('toolbar', { name: 'Selected text' })
}

async function menu(page: Page) {
  await inside(await select(page))
}

async function reply(page: Page) {
  const toolbar = await select(page)
  await toolbar.getByRole('button', { name: 'Reply', exact: true }).click()
  const box = page.getByRole('textbox', { name: 'Reply to the selected text' })
  await box.and(page.locator(':focus')).waitFor()
  await box.fill('Check the first case.\nWhat happens next?\nDoes it still work after a restart?')
  await inside(box.locator('..'))
}

export default {
  menu: { path, run: menu },
  'menu-phone': { path, size: [390, 844], run: menu },
  reply: { path, run: reply },
  'reply-phone': { path, size: [390, 844], run: reply },
} satisfies Shots
