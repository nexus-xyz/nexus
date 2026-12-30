import type { Page } from 'playwright-core'
import pdf from './pdf'
import type { Shots } from './shots'

const filter = (phone = false) => ({
  ...pdf.notes,
  run: async (page: Page) => {
    await pdf.notes.run(page)
    if (phone) {
      await page.setViewportSize({ width: 390, height: 844 })
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByRole('tab', { name: 'Notes' }).click()
    }
    const first = page.getByRole('group', { name: 'Show only' }).getByRole('button').first()
    await first.hover()
    if (await first.getAttribute('title')) throw new Error('Notes filter offers a page shortcut')
    const label = await page.getByRole('tooltip').innerText()
    if (/\d/.test(label)) throw new Error('Notes filter has no number shortcut')
  },
})

const draw = (phone = false) => ({
  ...pdf.selectionBar,
  settings: { paneWidth: 380, reduceMotion: phone },
  run: async (page: Page) => {
    await pdf.selectionBar.run(page)
    await page.keyboard.press('Escape')
    if (phone) {
      await page.setViewportSize({ width: 390, height: 844 })
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
    }
    await page.getByRole('button', { name: 'Draw', exact: true }).click()
    const bar = page.getByRole('toolbar', { name: 'Draw' })
    await bar.waitFor()
    await bar.evaluate(async (el) => {
      await Promise.all(el.getAnimations().map((a) => a.finished))
      const { left, width } = el.getBoundingClientRect()
      const frame = (el as HTMLElement).offsetParent!.getBoundingClientRect()
      if (Math.abs(left + width / 2 - frame.left - frame.width / 2) > 1) throw new Error('Draw is not centered')
      // The starting style sets the horizontal translation to zero.
      if (parseFloat(getComputedStyle(el).translate)) throw new Error('Draw moves sideways on entry')
    })
  },
})

export default {
  filter: filter(),
  'filter-phone': filter(true),
  draw: draw(),
  'draw-phone': draw(true),
  selection: {
    ...pdf.selectionBar,
    run: async (page) => {
      await pdf.selectionBar.run(page)
      await page.getByRole('group', { name: 'Highlight' }).getByRole('button').first().hover()
      await page.getByRole('tooltip').filter({ hasText: '1' }).waitFor()
    },
  },
} satisfies Shots
