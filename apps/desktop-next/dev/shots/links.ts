import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Links that lead to one message (docs/WEB.md, "Addresses"). It is in the middle of the page, or near it at an end.

/** The marked message has `words`, and stands in the view of its list. */
const inSight = (page: Page, words: string, list = 'Messages') => page.getByRole('log', { name: list }).locator('[aria-current="true"]').filter({ hasText: words }).waitFor().then(() => seen(page, words, list))
async function seen(page: Page, words: string, list?: string) {
  const log = page.getByRole('log', list ? { name: list } : {}).first()
  const line = log.getByText(words).first()
  await line.waitFor()
  for (let tries = 0; ; tries++) {
    const [box, own] = [await log.boundingBox(), await line.boundingBox()]
    if (box && own && own.y >= box.y && own.y + own.height <= box.y + box.height) return
    if (tries > 20) throw new Error(`"${words}" is not in sight`)
    await page.waitForTimeout(100)
  }
}
const NARROW = { size: [390, 780] as [number, number] }
/** The first of two answers that say the same is after the question about stop 5. */
const session = (page: Page) => seen(page, 'What is at stop 5?')
const thread = (page: Page) => inSight(page, 'The quick start is much shorter', 'Replies')

export default {
  session: { world: 'linked', path: '/session/ch_route?message=chm_10', run: session },
  'session-narrow': { world: 'linked', path: '/session/ch_route?message=chm_10', run: session, ...NARROW },
  gone: { world: 'linked', path: '/session/ch_route?message=chm_999', run: (page) => page.getByText("Couldn't find that message").waitFor() },
  channel: { world: 'linked', path: '/channel/general?message=hello', run: (page) => inSight(page, 'Morning. The new docs are live') },
  thread: { world: 'linked', path: '/channel/general?thread=hello&message=m25', run: thread },
  // Search leads to the message too, one that is further back than the channel shows at first.
  search: {
    world: 'linked',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'Search messages' }).click()
      await page.getByRole('textbox', { name: 'Search messages' }).fill('Standup note 1')
      await page.keyboard.press('Enter')
      await page.getByRole('dialog').getByRole('button').filter({ hasText: /Standup note 1$/ }).click()
      await page.getByRole('log', { name: 'Replies' }).locator('[aria-current="true"]').filter({ hasText: /Standup note 1$/ }).waitFor()
    },
  },
} satisfies Shots
