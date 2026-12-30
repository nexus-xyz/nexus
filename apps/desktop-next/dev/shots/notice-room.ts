import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import bots from './bots'
import changes from './changes'
import inbox from './inbox'
import messages from './messages'
import toasts from './toasts'
import type { Shots } from './shots'

function clear(shot: Shots[string], action?: 'Commit' | 'Ask for a change') {
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run!(page)
      const notice = page.getByRole('region', { name: 'Notifications (F8)' }).getByRole('listitem').first()
      await notice.waitFor()
      await page.evaluate(() => window.dispatchEvent(new Event('blur')))
      await page.waitForTimeout(600)
      const top = action
        ? (await page
            .getByRole(action === 'Commit' ? 'button' : 'textbox', { name: action, exact: true })
            .last()
            .boundingBox())!.y
        : await page.locator('[data-bottom-bar]:visible').evaluateAll((bars) => Math.min(...bars.map((bar) => bar.getBoundingClientRect().top)))
      assert.ok(Number.isFinite(top))
      const box = (await notice.boundingBox())!
      assert.ok(box.y > 0 && box.y + box.height <= top, `notice ends at ${box.y + box.height}, actions begin at ${top}`)
    },
  }
}

export default {
  one: clear(toasts.one),
  narrow: clear(toasts.phone),
  archived: clear(messages.archived),
  commit: clear(changes.discarded, 'Commit'),
  review: clear(inbox['review-ask'], 'Ask for a change'),
  bot: clear(bots['plan-refused-change']),
} satisfies Shots
