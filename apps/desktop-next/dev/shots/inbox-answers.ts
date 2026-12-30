import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import inbox from './inbox'
import type { Shots } from './shots'

function answer(key: boolean) {
  return async (page: Page) => {
    await inbox.you.run(page)
    const card = page.getByRole('group', { name: /Which date library/ })
    const first = card.getByRole('button', { name: 'Temporal' })
    const second = card.getByRole('button', { name: 'date-fns' })
    await first.scrollIntoViewIfNeeded()
    assert.equal((await first.boundingBox())!.y, (await second.boundingBox())!.y)
    await page.waitForTimeout(700)
    if (key) await first.press('Enter')
    else await first.click()
    await card.waitFor({ state: 'detached' })
  }
}

export default {
  click: { ...inbox.you, size: [390, 844], run: answer(false) },
  enter: { ...inbox.you, size: [390, 844], run: answer(true) },
  review: {
    ...inbox['choices-answered'],
    size: [390, 844],
    run: async (page) => {
      await inbox['choices-answered'].run(page)
      const review = page.getByRole('group', { name: 'Send these answers?' })
      const skip = review.getByRole('button', { name: 'Skip' })
      const submit = review.getByRole('button', { name: 'Submit answer' })
      await submit.scrollIntoViewIfNeeded()
      assert.equal((await skip.boundingBox())!.y, (await submit.boundingBox())!.y)
    },
  },
  first: {
    ...inbox.choices,
    run: async (page) => {
      await inbox.choices.run(page)
      const first = page.getByRole('radio', { name: /Admins/ })
      await first.focus()
      assert.ok(await first.evaluate((el) => el.getBoundingClientRect().top > el.closest('.scroll-y')!.getBoundingClientRect().top))
    },
  },
} satisfies Shots
