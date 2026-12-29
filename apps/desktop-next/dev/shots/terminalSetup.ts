import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const setup = {
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Show steps' }).last().click()
    await page.getByText('nexus spend').scrollIntoViewIfNeeded()
    const broken = await page.evaluate(() => {
      const code = Array.from(document.querySelectorAll('code')).find((one) => one.textContent?.includes('single word pong'))
      const text = code?.firstChild
      if (!code || !text || text.nodeType !== Node.TEXT_NODE) return 'missing command'
      const whole = code.textContent!
      for (const word of whole.matchAll(/\S+/g)) {
        // A line may break at a hyphen, as in a flag.
        if (word[0].includes('-')) continue
        const range = document.createRange()
        range.setStart(text, word.index!)
        range.setEnd(text, word.index! + word[0].length)
        const lines = new Set(Array.from(range.getClientRects()).map((r) => Math.round(r.top))).size
        if (lines > 1) return `"${word[0]}" across ${lines} lines`
      }
      return ''
    })
    assert.equal(broken, '', `The command breaks ${broken}`)
  },
}

export default { wide: setup, phone: { ...setup, size: [390, 844] } } satisfies Shots
