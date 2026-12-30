import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The message box under a finger: one short hint on one line, each control with room for a finger and inside the window,
// and New session that puts the cursor in the box when its page is already there.

const HOME = 'main textarea[data-composer]:not([inert] *)'

async function touch(page: Page) {
  const screen = await page.context().newCDPSession(page)
  await screen.send('Emulation.setTouchEmulationEnabled', { enabled: true })
  await page.waitForFunction(() => matchMedia('(pointer: coarse)').matches)
}

async function fits(page: Page) {
  await page.locator(HOME).waitFor()
  await page.waitForFunction(() => !document.querySelector('[data-shell]:not([inert] *) [data-strip] [class*="animate-shimmer"]'))
  const wrong = await page.evaluate((field) => {
    const box = document.querySelector<HTMLTextAreaElement>(field)!
    const wrong: string[] = []
    const style = getComputedStyle(box)
    if (parseFloat(style.fontSize) < 16) wrong.push(`words of ${style.fontSize}`)
    const pen = document.createElement('canvas').getContext('2d')!
    pen.font = `${style.fontSize} ${style.fontFamily}`
    const room = box.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
    if (pen.measureText(box.placeholder).width > room) wrong.push(`"${box.placeholder}" is cut`)
    if (box.clientHeight > 44) wrong.push(`the empty field is ${box.clientHeight} px tall`)
    for (const button of box.closest('[data-shell]')!.querySelectorAll('button')) {
      const { width, height, left, right } = button.getBoundingClientRect()
      const name = button.getAttribute('aria-label') ?? button.textContent
      if (width < 44 || height < 44) wrong.push(`${name} is ${width} x ${height}`)
      if (left < 0 || right > innerWidth) wrong.push(`${name} is past the edge`)
    }
    return wrong
  }, HOME)
  assert.deepEqual(wrong, [])
}

const empty = async (page: Page) => (await touch(page), await fits(page))

const again = async (page: Page) => {
  await empty(page)
  assert.equal(await page.getByRole('button', { name: 'Back', exact: true }).count(), 0, 'Back is there and goes nowhere')
  const box = page.locator(HOME)
  const words = 'Fix the login test'
  await box.fill(words)
  await box.blur()
  await page.getByRole('button', { name: 'New session', exact: true }).tap().catch(() => page.getByRole('button', { name: 'New session', exact: true }).click())
  // At once, and not after a wait: Safari opens the keyboard only within the press.
  assert.ok(await box.evaluate((el) => el === document.activeElement), 'New session did nothing')
  assert.equal(await box.inputValue(), words, 'The draft is gone')
}

const session = async (page: Page) => {
  await page.getByText('All 48 tests pass.').waitFor()
  await empty(page)
}

const bot = async (page: Page) => {
  await empty(page)
  const name = page.getByRole('heading', { name: 'Release notes', exact: true })
  assert.ok(await name.evaluate((el) => el.scrollWidth <= el.clientWidth), 'The name of the bot is cut')
  await page.getByRole('button', { name: 'Run now', exact: true }).waitFor()
}

const at = (width: number, run: (page: Page) => Promise<void>, path = '/') => ({ path, size: [width, 780] as [number, number], run })

export default {
  'home-320': at(320, empty),
  'home-375': at(375, empty),
  'home-430': at(430, empty),
  typed: at(375, again),
  'session-320': at(320, session, '/session/cs_login'),
  'session-375': at(375, session, '/session/cs_login'),
  'bot-375': { ...at(375, bot, '/bot/bot_release'), world: 'bots', refused: '403' },
} satisfies Shots
