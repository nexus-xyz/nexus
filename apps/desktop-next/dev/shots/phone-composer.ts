import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The message box under a finger: at the foot of each page and on the keyboard, one short hint on one line, one line of
// choices under it, each control with room for a finger and inside the window, and New session that puts the cursor in
// the box when its page is already there.

const HOME = 'main textarea[data-composer]:not([inert] *)'

export async function touch(page: Page) {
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
    const line = box.closest('[data-shell]')!.querySelector('[data-strip]')!.getBoundingClientRect()
    if (Math.abs(line.bottom - (innerHeight - 8)) > 1) wrong.push(`the line under the box ends at ${line.bottom} of ${innerHeight}`)
    if (line.height > 45) wrong.push(`the line under the box is ${line.height} px tall`)
    if (document.documentElement.scrollWidth > innerWidth) wrong.push('the page scrolls sideways')
    return wrong
  }, HOME)
  assert.equal(wrong.join('; '), '')
}

const empty = async (page: Page) => (await touch(page), await fits(page))

const again = async (page: Page) => {
  await empty(page)
  assert.equal(await page.getByRole('button', { name: 'Back', exact: true }).count(), 0, 'Back is there and goes nowhere')
  const box = page.locator(HOME)
  const words = 'Fix the login test'
  await box.fill(words)
  await box.blur()
  // It is in the sidebar here: the page is the one of a new session.
  assert.equal(await page.getByRole('button', { name: 'New session', exact: true }).count(), 0)
  await page.getByRole('button', { name: 'Show sidebar', exact: true }).click()
  await page.getByRole('button', { name: 'Search', exact: true }).waitFor()
  await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'New session', exact: true }).click()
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

/** As Safari says it: the page stays as tall as it was, and less of it is seen. */
const keyboard = (page: Page, height: number, top = 0) =>
  page.evaluate(([height, top]) => {
    Object.defineProperty(visualViewport!, 'height', { configurable: true, value: height })
    Object.defineProperty(visualViewport!, 'offsetTop', { configurable: true, value: top })
    visualViewport!.dispatchEvent(new Event('resize'))
  }, [height, top] as const)

/** The line under the box ends there, once the page has settled. */
const footAt = (page: Page, bottom: number) =>
  page.waitForFunction((bottom) => Math.abs(document.querySelector('[data-strip]:not([inert] *)')!.getBoundingClientRect().bottom - bottom) < 1, bottom)

/** On the keyboard, also where Safari moved the page up, and back at the foot after it. */
const typing = async (page: Page) => {
  await empty(page)
  await page.locator(HOME).fill(Array.from({ length: 14 }, (_, n) => `Line ${n + 1} of a long message`).join('\n'))
  await keyboard(page, 440, 60)
  await footAt(page, 440 + 60 - 8)
  const box = await page.locator(HOME).boundingBox()
  assert.ok(box!.y > 60 + 44, 'The box grew over the bar')
  await keyboard(page, 780)
  await footAt(page, 780 - 8)
  await keyboard(page, 440)
}

const more = async (page: Page) => {
  await empty(page)
  await page.getByRole('button', { name: 'More choices' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Microphone' }).waitFor()
}

const behind = async (page: Page) => {
  await empty(page)
  await page.getByRole('button', { name: 'Background', exact: true }).click()
  const box = (await page.getByRole('radiogroup', { name: 'Background' }).boundingBox())!
  assert.ok(box.x >= 0 && box.x + box.width <= page.viewportSize()!.width, 'The choices are past the edge')
}

const at = (width: number, run: (page: Page) => Promise<void>, path = '/') => ({ path, size: [width, 780] as [number, number], run })

export default {
  'home-320': at(320, empty),
  'home-375': at(375, empty),
  'home-430': at(430, empty),
  typed: at(375, again),
  keyboard: at(375, typing),
  'session-keyboard': at(375, async (page) => (await page.getByText('All 48 tests pass.').waitFor(), await typing(page)), '/session/cs_login'),
  more: at(320, more),
  background: at(320, behind),
  schedule: at(375, empty, '/schedules/new'),
  nexus: { ...at(375, empty, '/nexus'), world: 'nexus-many' },
  'home-many': { ...at(320, empty), size: [320, 568], world: 'many' },
  'session-320': at(320, session, '/session/cs_login'),
  'session-375': at(375, session, '/session/cs_login'),
  'bot-375': { ...at(375, bot, '/bot/bot_release'), world: 'bots', refused: '403' },
} satisfies Shots
