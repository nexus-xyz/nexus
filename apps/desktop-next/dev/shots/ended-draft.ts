import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import cloud, { endedTyping } from './cloud'
import type { Shots } from './shots'

const ended = cloud['ended-typing']
function move(key: boolean) {
  return async (page: Page) => {
    await ended.run(page)
    const next = page.getByRole('button', { name: 'Move to a new session' })
    if (key) await next.press('Enter')
    else await next.click()
    const draft = page.locator('main [data-view]:not([inert]) textarea[data-composer]')
    assert.match(await draft.inputValue(), /Then the machine dies\s+And keep the old anchors/)
  }
}

export default {
  ended,
  attached: { ...ended, run: (page) => endedTyping(page, 'anchors.csv') },
  click: { ...ended, run: move(false) },
  enter: { ...ended, run: move(true) },
} satisfies Shots
