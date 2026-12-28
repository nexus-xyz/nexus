import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The connector tile in the gallery, at three widths. It also checks the clicks, the keyboard, the equal heights of a
// row and that a narrow column keeps its words inside the card.

const section = 'ConnectorTile · ConnectorGrid'

const scrollToSection = (page: Page) =>
  page.evaluate((name: string) => {
    for (const pane of Array.from(document.querySelectorAll('[data-gallery-pane]'))) {
      for (const heading of Array.from(pane.querySelectorAll('h2'))) {
        if (heading.textContent === name) heading.closest('section')?.scrollIntoView({ block: 'start' })
      }
    }
  }, section)

const run = async (page: Page) => {
  await page.getByRole('heading', { name: section }).first().waitFor()
  await scrollToSection(page)

  const pane = page.locator('[data-gallery-pane="light"]')
  const region = pane.locator('section').filter({ hasText: section }).first()
  const github = region.locator('article').filter({ hasText: 'GitHub' }).first()
  const manage = github.getByRole('button', { name: 'Manage', exact: true })
  const opened = page.getByText('Opened GitHub', { exact: true })

  // The action is a button of its own: it does not open the tile. Empty space in the tile does.
  await manage.click()
  await page.waitForTimeout(150)
  if (await opened.count()) throw new Error('A click on the action opened the tile')
  const box = await github.boundingBox()
  if (!box) throw new Error('The GitHub tile has no box')
  await page.mouse.click(box.x + 8, box.y + box.height - 8)
  await opened.waitFor()
  await page.getByRole('button', { name: 'Dismiss' }).first().click()
  await opened.waitFor({ state: 'detached' })

  // Tab reaches the tile, then its action. The ring is drawn around the whole tile.
  const before = await page.evaluate((name: string) => {
    const light = document.querySelector('[data-gallery-pane="light"]')
    const here = Array.from(light?.querySelectorAll('section') ?? []).find((one) => one.querySelector('h2')?.textContent === name)
    const tile = here?.querySelector('article')
    const button = tile?.querySelector('h3 button')
    const all = Array.from(document.querySelectorAll<HTMLElement>('button, a[href], input, textarea, select, [tabindex]:not([tabindex="-1"])')).filter((one) => {
      const r = one.getBoundingClientRect()
      return r.width > 0 && r.height > 0 && !one.matches(':disabled') && one.getAttribute('aria-hidden') !== 'true' && !one.closest('[inert]')
    })
    const at = all.indexOf(button as HTMLElement)
    if (at < 1) return null
    all[at - 1]!.focus()
    return (all[at - 1]!.getAttribute('aria-label') ?? all[at - 1]!.textContent ?? '').trim()
  }, section)
  if (before === null) throw new Error('No button before the tile to tab from')

  await page.keyboard.press('Tab')
  const first = await page.evaluate(() => {
    const active = document.activeElement
    const button = active instanceof HTMLElement && active.closest('article')?.querySelector('h3 button') === active ? active : null
    if (!button) return { text: active?.textContent?.trim() ?? '', ring: null }
    const tile = button.closest('article')!.getBoundingClientRect()
    const after = getComputedStyle(button, '::after')
    return {
      text: button.textContent?.trim() ?? '',
      ring: {
        boxShadow: after.boxShadow,
        width: Number.parseFloat(after.width),
        height: Number.parseFloat(after.height),
        tileWidth: tile.width,
        tileHeight: tile.height,
        radius: after.borderRadius,
      },
    }
  })
  if (first.text !== 'GitHub' || !first.ring) throw new Error(`Tab stopped at ${first.text || 'nothing'} instead of the GitHub tile`)
  if (!first.ring.boxShadow || first.ring.boxShadow === 'none') throw new Error('The tile button has no focus ring')
  if (Math.abs(first.ring.width - first.ring.tileWidth) > 1 || Math.abs(first.ring.height - first.ring.tileHeight) > 1)
    throw new Error(`The focus ring is ${first.ring.width}×${first.ring.height}, not the tile's ${first.ring.tileWidth}×${first.ring.tileHeight}`)

  await page.keyboard.press('Tab')
  const second = await page.evaluate(() => {
    const active = document.activeElement
    const tile = active?.closest('article')
    return {
      text: active?.textContent?.trim() ?? '',
      tile: tile?.querySelector('h3 button')?.textContent?.trim() ?? '',
    }
  })
  if (second.text !== 'Manage' || second.tile !== 'GitHub') throw new Error(`Tab went to ${second.text || 'nothing'} in ${second.tile || 'no tile'}, not Manage in GitHub`)
  await page.evaluate(() => {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
  })
  await scrollToSection(page)

  // Heights of one row, and what sticks out of a tile, at this width and in a 220 px column.
  const layout = await page.evaluate((name: string) => {
    const light = document.querySelector('[data-gallery-pane="light"]')
    const here = Array.from(light?.querySelectorAll('section') ?? []).find((one) => one.querySelector('h2')?.textContent === name)
    if (!here) throw new Error('No tile section')
    const grid = here.querySelector('article')?.parentElement
    if (!grid) throw new Error('No tile grid')

    const measured = Array.from(here.querySelectorAll('article')).map((tile) => {
      const r = tile.getBoundingClientRect()
      const name = tile.querySelector('h3 button')?.textContent?.trim() ?? ''
      const foot = Array.from(tile.children).some((one) => one.tagName === 'DIV' && one.className.includes('mt-auto'))
      const overflow: string[] = []
      if (tile.scrollWidth > tile.clientWidth + 0.5) overflow.push(`scroll ${tile.scrollWidth}>${tile.clientWidth}`)
      for (const el of Array.from(tile.querySelectorAll('*'))) {
        const b = el.getBoundingClientRect()
        if (b.width === 0 && b.height === 0) continue
        let hidden = false
        for (let p = el.parentElement; p && p !== tile; p = p.parentElement) {
          const style = getComputedStyle(p)
          if (style.overflowX !== 'visible' || style.overflowY !== 'visible') {
            hidden = true
            break
          }
        }
        if (hidden) continue
        if (b.left < r.left - 0.5 || b.right > r.right + 0.5) overflow.push(`${el.tagName.toLowerCase()} ${Math.round(b.left - r.left)}..${Math.round(b.right - r.left)} of ${Math.round(r.width)}`)
      }
      return { name, top: Math.round(r.top), height: r.height, width: r.width, foot, overflow }
    })

    const rows: { top: number; heights: number[]; foot: boolean[] }[] = []
    for (const tile of measured) {
      // Group by the top of the box, in whole pixels.
      let row = rows.find((one) => Math.abs(one.top - tile.top) <= 1)
      if (!row) {
        row = { top: tile.top, heights: [], foot: [] }
        rows.push(row)
      }
      row.heights.push(tile.height)
      row.foot.push(tile.foot)
    }
    const mixedRows = rows.filter((one) => one.foot.some(Boolean) && one.foot.some((v) => !v)).length
    const gridScroll = grid.scrollWidth > grid.clientWidth + 0.5 ? `${grid.scrollWidth}>${grid.clientWidth}` : ''

    const actual = { grid: grid.getBoundingClientRect().width, section: here.getBoundingClientRect().width, pane: here.closest('[data-gallery-pane]')?.getBoundingClientRect().width ?? 0 }
    const widthBefore = grid.style.width
    grid.style.width = '220px'
    const narrow = Array.from(here.querySelectorAll('article')).map((tile) => {
      const r = tile.getBoundingClientRect()
      const name = tile.querySelector('h3 button')?.textContent?.trim() ?? ''
      const overflow: string[] = []
      if (tile.scrollWidth > tile.clientWidth + 0.5) overflow.push(`scroll ${tile.scrollWidth}>${tile.clientWidth}`)
      for (const el of Array.from(tile.querySelectorAll('*'))) {
        const b = el.getBoundingClientRect()
        if (b.width === 0 && b.height === 0) continue
        let hidden = false
        for (let p = el.parentElement; p && p !== tile; p = p.parentElement) {
          const style = getComputedStyle(p)
          if (style.overflowX !== 'visible' || style.overflowY !== 'visible') {
            hidden = true
            break
          }
        }
        if (hidden) continue
        if (b.left < r.left - 0.5 || b.right > r.right + 0.5) overflow.push(`${el.tagName.toLowerCase()} ${Math.round(b.left - r.left)}..${Math.round(b.right - r.left)} of ${Math.round(r.width)}`)
      }
      return { name, height: r.height, width: r.width, overflow }
    })
    grid.style.width = '472px'
    const two = Array.from(here.querySelectorAll('article')).map((tile) => {
      const r = tile.getBoundingClientRect()
      const foot = Array.from(tile.children).some((one) => one.tagName === 'DIV' && one.className.includes('mt-auto'))
      return { top: Math.round(r.top), height: r.height, width: r.width, foot }
    })
    const twoRows: { top: number; heights: number[]; foot: boolean[] }[] = []
    for (const tile of two) {
      let row = twoRows.find((one) => Math.abs(one.top - tile.top) <= 1)
      if (!row) {
        row = { top: tile.top, heights: [], foot: [] }
        twoRows.push(row)
      }
      row.heights.push(tile.height)
      row.foot.push(tile.foot)
    }
    const mixedTwo = twoRows.filter((one) => one.foot.some(Boolean) && one.foot.some((v) => !v)).length
    grid.style.width = widthBefore

    return { actual, measured, rows, mixedRows, gridScroll, narrow, two, twoRows, mixedTwo }
  }, section)

  const viewport = page.viewportSize()!
  const widths = layout.measured.map((one) => `${one.name.split(' ')[0]} ${one.width.toFixed(0)}px${one.foot ? ' foot' : ' no foot'} ${one.height.toFixed(0)}h`).join(', ')
  const rowHeights = layout.rows.map((row) => row.heights.map((one) => one.toFixed(1)).join('/')).join('; ')
  const twoHeights = layout.twoRows.map((row) => row.heights.map((one) => one.toFixed(1)).join('/')).join('; ')
  console.log(
    `connector-tile ${viewport.width}px: pane ${layout.actual.pane.toFixed(0)}, section ${layout.actual.section.toFixed(0)}, grid ${layout.actual.grid.toFixed(0)}; rows [${rowHeights}] (mixed ${layout.mixedRows}); tiles ${widths}; two-column [${twoHeights}] (mixed ${layout.mixedTwo}, tiles ${layout.two.map((one) => one.width.toFixed(0)).join('/')}); 220px column [${layout.narrow.map((one) => `${one.width.toFixed(0)}×${one.height.toFixed(0)}`).join(', ')}]; focus ring ${first.ring.width.toFixed(0)}×${first.ring.height.toFixed(0)} of ${first.ring.tileWidth.toFixed(0)}×${first.ring.tileHeight.toFixed(0)} (${first.ring.boxShadow})`,
  )

  for (const tile of layout.measured) if (tile.overflow.length) throw new Error(`At ${viewport.width}px, ${tile.name} overflows: ${tile.overflow.join(', ')}`)
  if (layout.gridScroll) throw new Error(`At ${viewport.width}px, the grid overflows: ${layout.gridScroll}`)
  for (const row of layout.rows) {
    const heights = row.heights
    if (Math.max(...heights) - Math.min(...heights) > 1) throw new Error(`At ${viewport.width}px, a row has different heights: ${heights.map((one) => one.toFixed(1)).join(', ')}`)
  }
  if (viewport.width >= 640) {
    if (layout.mixedTwo === 0) throw new Error('No two-column row mixes a foot with no foot')
    for (const row of layout.twoRows) {
      const heights = row.heights
      if (Math.max(...heights) - Math.min(...heights) > 1) throw new Error(`In a two-column row, heights differ: ${heights.map((one) => one.toFixed(1)).join(', ')}`)
    }
  }
  for (const tile of layout.narrow) {
    if (tile.overflow.length) throw new Error(`In a 220 px column, ${tile.name} overflows: ${tile.overflow.join(', ')}`)
    if (Math.abs(tile.width - 220) > 1) throw new Error(`The narrow column is ${tile.width}px, not 220px`)
  }
}

const view = { path: '/gallery', run } satisfies Shots[string]

export default {
  wide: { ...view, size: [1280, 800] },
  middle: { ...view, size: [860, 900] },
  phone: { ...view, size: [390, 844] },
} satisfies Shots
