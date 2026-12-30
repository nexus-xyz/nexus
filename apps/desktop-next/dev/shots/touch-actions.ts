import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import changes from './changes'
import commands from './commands'
import session from './session'
import type { Shots } from './shots'

async function touch(page: Page) {
  const screen = await page.context().newCDPSession(page)
  await screen.send('Emulation.setTouchEmulationEnabled', { enabled: true })
  await page.waitForFunction(() => matchMedia('(hover: none)').matches)
}

// Playwright considers a transparent button visible, even if its whole toolbar is transparent.
async function visible(button: Locator) {
  await button.waitFor()
  assert.ok(await button.evaluate((el) => el.checkVisibility({ checkOpacity: true })), `${button} is transparent`)
}

async function queue(page: Page) {
  await touch(page)
  await session.queue.run(page)
  const list = page.getByRole('list', { name: 'Queued messages' })
  const send = list.getByRole('button', { name: 'Send now' })
  const words = list.getByText('Also change the icons')
  await visible(list.getByRole('button', { name: 'Remove' }))
  const text = await words.boundingBox()
  const action = await send.boundingBox()
  assert.ok(text && action && text.width > 0 && text.x + text.width <= action.x, 'The actions cover the queued message')
}

async function sent(page: Page) {
  await touch(page)
  const copy = page.getByRole('log').getByRole('button', { name: 'Copy message', exact: true }).first()
  await copy.scrollIntoViewIfNeeded()
  await visible(copy)
}

async function diagram(page: Page) {
  await touch(page)
  const picture = page.getByRole('img', { name: 'Mermaid diagram' }).first()
  await picture.locator('svg').waitFor({ timeout: 45_000 })
  const toggle = page.getByRole('button', { name: 'Show code', exact: true }).first()
  await toggle.scrollIntoViewIfNeeded()
  await visible(toggle)
}

const diff = {
  ...changes.unified,
  run: async (page: Page) => {
    await touch(page)
    await changes.unified.run(page)
    await visible(page.getByRole('button', { name: /^Discard the changes in/ }).first())
    await visible(page.getByRole('button', { name: 'Discard this part' }).first())
  },
}
const history = {
  ...commands.history,
  run: async (page: Page) => {
    await touch(page)
    await commands.history.run(page)
    await visible(page.getByRole('button', { name: 'Delete from command history' }).first())
  },
}

const phone: [number, number] = [390, 844]
export default {
  diff,
  'diff-phone': { ...diff, size: phone },
  history,
  'history-phone': { ...history, size: phone },
  queue: { path: session.queue.path, run: queue },
  'queue-phone': { path: session.queue.path, size: phone, run: queue },
  sent: { path: session.open.path, run: sent },
  'sent-phone': { path: session.open.path, size: phone, run: sent },
  diagram: { world: 'conversation', path: '/session/cs_reading', run: diagram },
  'diagram-phone': { world: 'conversation', path: '/session/cs_reading', size: phone, run: diagram },
} satisfies Shots
