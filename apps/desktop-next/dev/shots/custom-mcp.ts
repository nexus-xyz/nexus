import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const row = (page: Page) => page.getByRole('button', { name: 'Custom MCP server' })
const hint = 'Add your own server in Settings.'

/** The row is in the page, inside the viewport, and nothing runs off the side. */
async function fits(page: Page, state: string) {
  await row(page).scrollIntoViewIfNeeded()
  await page.getByText(hint).scrollIntoViewIfNeeded()
  const size = await page.evaluate((state) => {
    const button = Array.from(document.querySelectorAll('button')).find((one) => one.textContent?.trim() === 'Custom MCP server')!
    const section = button.closest('section')!
    const scroller = button.closest('.scroll-y')!
    const s = section.getBoundingClientRect()
    const b = button.getBoundingClientRect()
    return {
      state,
      width: innerWidth,
      height: innerHeight,
      documentWidth: document.documentElement.scrollWidth,
      documentClient: document.documentElement.clientWidth,
      pageWidth: scroller.scrollWidth,
      pageClient: scroller.clientWidth,
      section: { left: Math.round(s.left), right: Math.round(s.right), top: Math.round(s.top), bottom: Math.round(s.bottom), width: Math.round(s.width), height: Math.round(s.height) },
      button: { left: Math.round(b.left), right: Math.round(b.right), top: Math.round(b.top), bottom: Math.round(b.bottom), width: Math.round(b.width), height: Math.round(b.height) },
    }
  }, state)
  if (size.documentWidth > size.documentClient) throw new Error(`${state}: document scrollWidth ${size.documentWidth} > clientWidth ${size.documentClient}`)
  if (size.pageWidth > size.pageClient) throw new Error(`${state}: page scrollWidth ${size.pageWidth} > clientWidth ${size.pageClient}`)
  for (const [what, box] of [['row', size.section], ['button', size.button]] as const) {
    if (box.left < 0 || box.right > size.width) throw new Error(`${state}: ${what} runs off the side: ${JSON.stringify(box)} in ${size.width}`)
    if (box.top < 0 || box.bottom > size.height) throw new Error(`${state}: ${what} is not in view: ${JSON.stringify(box)} in ${size.height}`)
  }
  return size
}

const at = (size: [number, number]) => ({
  path: '/settings?section=connections',
  size,
  run: async (page: Page) => {
    await row(page).waitFor()
    await page.getByText(hint).waitFor()
    await fits(page, `${size[0]}x${size[1]}`)
  },
})

const nothing = {
  path: '/settings?section=connections',
  size: [1280, 800] as [number, number],
  run: async (page: Page) => {
    await page.getByLabel('Search connectors').fill('sam@example')
    await page.getByRole('button', { name: 'Show all connectors' }).waitFor()
    await row(page).waitFor()
    await page.getByText(hint).waitFor()
    await fits(page, 'nothing')
  },
}

export default {
  wide: at([1280, 800]),
  medium: at([860, 900]),
  phone: at([390, 844]),
  nothing,
  // The desktop app has the page of MCP servers: the row opens it.
  opens: {
    path: '/settings?section=connections',
    run: async (page: Page) => {
      await row(page).scrollIntoViewIfNeeded()
      await row(page).click()
      await page.getByRole('heading', { name: 'MCP servers', level: 2 }).waitFor()
      await page.getByRole('button', { name: 'Add server' }).waitFor()
      if (!new URL(page.url()).hash.includes('section=mcp')) throw new Error(`Still at ${page.url()}`)
    },
  },
  // The catalog is empty: the empty state stays as it was, above the row.
  empty: {
    world: 'no-connectors',
    path: '/settings?section=connections',
    run: async (page: Page) => {
      const title = page.getByText('No connectors are available')
      await title.waitFor()
      await page.getByText('Ask your administrator to make a connector available, then refresh this page.').waitFor()
      await row(page).waitFor()
      const boxes = await page.evaluate(() => {
        const title = Array.from(document.querySelectorAll('div')).find((one) => one.textContent === 'No connectors are available')!
        const button = Array.from(document.querySelectorAll('button')).find((one) => one.textContent?.trim() === 'Custom MCP server')!
        const a = title.getBoundingClientRect()
        const p = title.parentElement!.getBoundingClientRect()
        const b = button.getBoundingClientRect()
        return { titleTop: Math.round(a.top), rowTop: Math.round(b.top), centered: Math.abs((a.left + a.right) / 2 - (p.left + p.right) / 2) < 2 }
      })
      if (!boxes.centered) throw new Error('The empty state is not centred')
      if (boxes.rowTop <= boxes.titleTop) throw new Error('The row is over the empty state')
    },
  },
  // The organization's Connectors page has no such row, also when its search finds nothing.
  organization: {
    path: '/settings?section=connector-rules',
    run: async (page: Page) => {
      await page.getByText('Access', { exact: true }).waitFor()
      if (await page.getByText('Custom MCP server').count()) throw new Error('The organization page has the custom server row')
      await page.getByLabel('Search connectors').fill('sam@example')
      await page.getByRole('button', { name: 'Show all connectors' }).waitFor()
      await page.getByText('No matching connectors').scrollIntoViewIfNeeded()
      if (await page.getByText('Custom MCP server').count()) throw new Error('The organization page has the custom server row with no matches')
    },
  },
} satisfies Shots
