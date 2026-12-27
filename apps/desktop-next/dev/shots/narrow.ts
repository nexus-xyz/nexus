import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The side pane in a narrow window: with every tool, nothing of it may be past the window's right edge.

const TOOLS = ['Changes', 'Files', 'Agents', 'Commands']

async function every(page: Page) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  const pane = page.getByRole('complementary', { name: 'Session tools' })
  const clipped: string[] = []
  for (const tool of TOOLS) {
    const tab = pane.getByRole('tab', { name: new RegExp(`^${tool}`) })
    if ((await tab.count()) === 0) {
      await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
      await page.getByRole('menuitem', { name: new RegExp(`^${tool}`) }).click()
    } else await tab.click()
    await page.waitForTimeout(400)
    // What sticks out of the window, or is cut by a box above it.
    const out = await pane.evaluate((aside) => {
      let edge = window.innerWidth
      for (let box = aside.parentElement; box; box = box.parentElement) if (getComputedStyle(box).overflowX !== 'visible') edge = Math.min(edge, box.getBoundingClientRect().right)
      const past = [aside, ...Array.from(aside.querySelectorAll('button, input, header'))].map((one) => one.getBoundingClientRect()).filter((r) => r.width > 0)
      return Math.round(Math.max(...past.map((r) => r.right)) - edge)
    })
    if (out > 0) clipped.push(`${tool} ${out}px`)
  }
  await pane.getByRole('tab', { name: /^Changes/ }).click()
  if (clipped.length) throw new Error(`Past the right edge: ${clipped.join(', ')}`)
}

export default {
  '900': { world: 'workbench', path: '/session/cs_bench', size: [900, 700], run: every },
  '760': { world: 'workbench', path: '/session/cs_bench', size: [760, 700], run: every },
  /** The widest sidebar and pane a person can have asked for. */
  wide: { world: 'workbench', path: '/session/cs_bench', size: [900, 700], settings: { sidebarWidth: 420, paneWidth: 900 }, run: every },
  /** Escape and a press beside it put the drawer away; so does its close button. */
  away: {
    world: 'workbench',
    path: '/session/cs_bench',
    size: [900, 700],
    run: async (page) => {
      const pane = page.getByRole('complementary', { name: 'Session tools' })
      const open = page.getByRole('button', { name: 'Show the side pane' })
      await open.click()
      await page.keyboard.press('Escape')
      await pane.waitFor({ state: 'detached' })
      await open.click()
      await page.mouse.click(420, 300)
      await pane.waitFor({ state: 'detached' })
      await open.click()
      await page.getByRole('button', { name: 'Close the pane' }).click()
      await pane.waitFor({ state: 'detached' })
      await open.click()
      // Widening brings back the docked choice, which was never opened.
      await page.setViewportSize({ width: 1280, height: 700 })
      await pane.waitFor({ state: 'detached' })
      await page.setViewportSize({ width: 900, height: 700 })
      await open.click()
    },
  },
} satisfies Shots
