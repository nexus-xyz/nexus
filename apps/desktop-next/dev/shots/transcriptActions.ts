import type { Page } from 'playwright-core'
import bots from './bots'
import messages from './messages'
import often from './often'
import type { Shots } from './shots'

const version = (example: typeof messages.askedAgain) => ({
  ...example,
  run: async (page: Page) => {
    await example.run(page)
    const back = page.getByRole('button', { name: 'Back to latest' })
    await back.scrollIntoViewIfNeeded()
    const dimmed = await back.evaluate((button) => {
      for (let node: Element | null = button; node; node = node.parentElement) {
        if (getComputedStyle(node).opacity !== '1') return true
        if (node.getAttribute('role') === 'note') break
      }
      return false
    })
    if (dimmed) throw new Error('Keep the way back to the latest version at full contrast')
  },
})

const event = {
  ...bots.talk,
  run: async (page: Page) => {
    await bots.talk.run(page)
    const button = page.getByRole('button', { name: /CI failed on #412/ })
    await button.scrollIntoViewIfNeeded()
    const gap = await button.evaluate((row) => row.parentElement!.getBoundingClientRect().right - row.lastElementChild!.getBoundingClientRect().right)
    if (Math.abs(gap) > 1) throw new Error(`The event ends ${gap}px before the edge`)
  },
}

export default {
  asked: version(messages.askedAgain),
  edited: version(often['old-version']),
  'edited-phone': { ...version(often['old-version']), size: [390, 844] },
  event,
  'event-phone': { ...event, size: [390, 844] },
} satisfies Shots
