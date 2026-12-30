import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The organization's connectors start with the list, not the requests: only decided requests here, so nothing waits above the search.
const noOpen = (page: Page) =>
  page.route('**/v1/connector-requests', async (route) => {
    const body = (await (await route.fetch()).json()) as { requests: { state: string }[]; held: number }
    await route.fulfill({ json: { ...body, requests: body.requests.filter((one) => one.state !== 'held'), held: 0 } })
  })

const settled = (page: Page) => page.waitForFunction(() => !document.querySelector('[role="status"][aria-label^="Loading"]'), undefined, { timeout: 20_000 })

const searchTop = (page: Page) =>
  page.evaluate(() => {
    const box = document.querySelector('input[aria-label="Search connectors"]')?.getBoundingClientRect()
    return box ? Math.round(box.top * 100) / 100 : null
  })

const overflow = (page: Page) =>
  page.evaluate(() => {
    const scrolls = Array.from(document.querySelectorAll<HTMLElement>('.scroll-y')).map((one) => [one.scrollWidth, one.clientWidth])
    return {
      page: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
      scrolls,
    }
  })

const fits = async (page: Page) => {
  const sizes = await overflow(page)
  assert.ok(sizes.page[0]! <= sizes.page[1]!, `the page scrolls sideways: ${sizes.page.join(' > ')}`)
  for (const [inside, outside] of sizes.scrolls) assert.ok(inside! <= outside!, `a pane scrolls sideways: ${inside} > ${outside}`)
}

const order = async (page: Page, selectors: readonly string[]) => {
  const tops = await page.evaluate((selectors) => selectors.map((selector) => document.querySelector(selector)?.getBoundingClientRect().top ?? null), [...selectors])
  assert.ok(tops.every((top) => top !== null), `a section is missing: ${selectors.filter((_, at) => tops[at] === null).join(', ')}`)
  assert.ok(tops.every((top, at) => at === 0 || top! > tops[at - 1]!), `the sections are out of order: ${tops.join(', ')}`)
}

const open = { path: '/settings?section=connector-rules' }

async function noOpenPage(page: Page, size: [number, number]) {
  await page.setViewportSize({ width: size[0], height: size[1] })
  await page.locator('h2[data-over]').waitFor()
  await noOpen(page)
  await page.evaluate(() => (location.hash = '#/settings?section=connector-rules'))
  await page.getByLabel('Search connectors').waitFor()
  await settled(page)
  const rulesTop = await searchTop(page)
  assert.ok(rulesTop !== null, 'the connector search is missing')
  const sizeBox = page.viewportSize()!
  const search = await page.getByLabel('Search connectors').boundingBox()
  assert.ok(search && search.y >= 0 && search.y + search.height <= sizeBox.height, 'the connector search is below the fold')
  await fits(page)
  await order(page, ['[data-anchor=rules]', 'section[aria-label="Write access"]', '[data-anchor=slack]', '[data-anchor=linear]', '[data-anchor=grants]', 'section[aria-label="Decided requests"]'])
  await page.evaluate(() => (location.hash = '#/settings?section=connections'))
  await page.waitForFunction(() => !document.querySelector('[data-anchor=rules]') && document.querySelector('input[aria-label="Search connectors"]'))
  await settled(page)
  const mineTop = await searchTop(page)
  assert.ok(mineTop !== null, 'the personal connector search is missing')
  assert.ok(rulesTop! <= mineTop!, `the organization search starts ${rulesTop! - mineTop!} px below the personal one: ${rulesTop} vs ${mineTop}`)
  await fits(page)
  await page.evaluate(() => (location.hash = '#/settings?section=connector-rules'))
  await page.waitForFunction(() => !!document.querySelector('[data-anchor=rules]'))
  await settled(page)
}

const noOpenShot = (size: [number, number]) => ({
  path: '/settings?section=appearance',
  size,
  run: (page: Page) => noOpenPage(page, size),
})

const failedShot = (size: [number, number]) => ({
  path: '/settings?section=appearance',
  size,
  refused: '500',
  run: async (page: Page) => {
    await page.setViewportSize({ width: size[0], height: size[1] })
    await page.route('**/v1/policies/connectors', (route) => route.fulfill({ status: 500, contentType: 'application/json', json: { error: { code: 'internal', message: 'Something went wrong.' } } }))
    await page.evaluate(() => (location.hash = '#/settings?section=connector-rules'))
    await page.getByText(/couldn't load/i).waitFor()
    const shown = await page.evaluate(() => ['slack', 'linear', 'grants'].map((anchor) => {
      const section = document.querySelector(`[data-anchor=${anchor}]`) as HTMLElement | null
      const box = section?.getBoundingClientRect()
      return { anchor, found: !!section, visible: !!section && getComputedStyle(section).visibility === 'visible', top: box?.top ?? null, height: box?.height ?? 0 }
    }))
    for (const one of shown) assert.ok(one.found && one.visible && one.height > 0 && one.top !== null && one.top >= 0, `${one.anchor} did not show when the rules failed`)
    await page.getByText('Bots and automations', { exact: true }).waitFor()
    await fits(page)
  },
})

const openShot = (size: [number, number]) => ({
  ...open,
  size,
  run: async (page: Page) => {
    await page.setViewportSize({ width: size[0], height: size[1] })
    await page.getByLabel('Search connectors').waitFor()
    await page.locator('[data-anchor=requests]').waitFor()
    await settled(page)
    await order(page, ['[data-anchor=requests]', '[data-anchor=rules]', 'section[aria-label="Write access"]', '[data-anchor=slack]', '[data-anchor=linear]', '[data-anchor=grants]', 'section[aria-label="Decided requests"]'])
    await fits(page)
  },
})

const marked = (page: Page, row: string) =>
  page.waitForFunction((row) => {
    const found = document.querySelector(`[data-anchor="${row}"]`)
    if (!found) return false
    const flash = found.matches('.flash-found') || !!found.querySelector('.flash-found')
    return flash && found.contains(document.activeElement)
  }, row, { timeout: 8000 })

export default {
  wide: noOpenShot([1280, 800]),
  narrow: noOpenShot([860, 900]),
  phone: noOpenShot([390, 844]),
  'wide-open': openShot([1280, 800]),
  'narrow-open': openShot([860, 900]),
  'phone-open': openShot([390, 844]),
  'wide-failed': failedShot([1280, 800]),
  'narrow-failed': failedShot([860, 900]),
  'phone-failed': failedShot([390, 844]),
  // A link from the settings search, and a row from a notice, lands on its section.
  links: {
    path: '/settings?section=appearance',
    run: async (page: Page) => {
      await page.setViewportSize({ width: 1280, height: 800 })
      for (const [row, query, label] of [
        ['rules', 'Access', 'Access'],
        ['slack', 'Slack', 'Slack'],
        ['linear', 'Linear bots', 'Linear bots'],
        ['grants', 'Connector grants', 'Bots and automations'],
      ] as const) {
        await page.evaluate(() => (location.hash = '#/settings?section=appearance'))
        await page.getByLabel('Search settings').fill(query)
        await page.getByRole('navigation', { name: 'Settings' }).getByRole('button').filter({ hasText: new RegExp(`${label}[\\s\\S]*Acme › Connectors`) }).first().click()
        await marked(page, row)
      }
      await page.evaluate(() => (location.hash = '#/settings?section=connector-rules&row=requests'))
      await marked(page, 'requests')
    },
  },
} satisfies Shots
