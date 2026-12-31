import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'crew', path: '/session/cs_held', search: '&retryStart' }

function retry(key: boolean) {
  return async (page: Page) => {
    const note = page.getByRole('status').filter({ hasText: /can't show the request|Couldn't load the request/ })
    await note.waitFor()
    assert.ok(await note.getByRole('button', { name: 'Stop' }).isVisible())
    const again = note.getByRole('button', { name: 'Try again' })
    assert.ok(await again.isVisible(), 'let the person read the request again')
    if (key) await again.press('Enter')
    else await again.click()
    const card = page.getByRole('group', { name: 'Start this in its own session?' })
    await card.getByRole('button', { name: 'Show the rest' }).waitFor()
    assert.equal(await card.getByRole('button', { name: 'New session' }).count(), 0)
    assert.equal(await note.count(), 0)
  }
}

export default {
  click: { ...at, run: retry(false) },
  enter: { ...at, run: retry(true) },
  failed: {
    ...at,
    run: (page) =>
      page
        .getByRole('status')
        .filter({ hasText: /can't show the request|Couldn't load the request/ })
        .waitFor(),
  },
} satisfies Shots
