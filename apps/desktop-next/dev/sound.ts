import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'

// What a screen reader, or a finger, needs of the view that is shown. Used by dev/smoke.ts after each of its steps.

export async function sound(page: Page) {
  // A view still loads, or a number changes and both are there for a moment: what counts is what stays.
  let wrong: string[]
  for (const end = Date.now() + 5_000; ; await page.waitForTimeout(200)) {
    wrong = await look(page)
    if (!wrong.length || Date.now() > end) break
  }
  assert.deepEqual(wrong, [])
}

async function look(page: Page): Promise<string[]> {
  // tsx wraps a named function in a helper of its own, which the page does not have.
  await page.evaluate('globalThis.__name ||= (fn) => fn')
  return page.evaluate(() => {
    const found: string[] = []
    const shown = (one: Element) => one.checkVisibility({ visibilityProperty: true, opacityProperty: false }) && !one.closest('[inert], [aria-hidden=true]')
    const all = (selector: string) => Array.from(document.querySelectorAll<HTMLElement>(selector)).filter(shown)
    const nameOf = (one: Element) => one.getAttribute('aria-label') ?? one.textContent ?? ''
    const words = (text: string) => ` ${text.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim()} `

    for (const tab of all('[role=tab][aria-controls]')) {
      if (!document.getElementById(tab.getAttribute('aria-controls')!)) found.push(`The tab “${nameOf(tab)}” names a panel that is not there`)
    }
    // Not the marks of the map beside a long conversation: a map is as dense as its conversation, and the bar's list of
    // messages does the same with large rows.
    for (const button of all('button[aria-label]:not([role], [aria-label^="Go to: "])')) {
      const { width, height } = button.getBoundingClientRect()
      if (width && (width < 24 || height < 24)) found.push(`“${nameOf(button)}” is ${width} by ${height}: less than 24 by 24`)
    }
    // Buttons only: what a list to pick from shows is its value, not its name.
    for (const button of all('button[aria-label]:not([role])')) {
      const seen = words(button.innerText)
      if (seen.trim() && !words(nameOf(button)).includes(seen)) found.push(`“${nameOf(button)}” leaves out words that show: “${button.innerText.replaceAll('\n', ' ')}”`)
    }
    if (!all('dialog, [role=dialog]').length && all('h1').length === 0) found.push('The view has no h1')
    let level = 0
    // Not what a message says: an agent writes its own headings.
    for (const heading of all('h1, h2, h3, h4, h5, h6').filter((one) => !one.closest('[role=log]'))) {
      const next = Number(heading.tagName[1])
      if (level && next > level + 1) found.push(`The heading “${heading.textContent}” is an h${next} after an h${level}`)
      level = next
    }
    for (const handle of all('[role=separator][tabindex]')) {
      if (!handle.closest('main, nav, aside, [role=region][aria-label]')) found.push(`“${nameOf(handle)}” is outside every landmark`)
    }
    return found
  })
}
