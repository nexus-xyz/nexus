import type { Page } from 'playwright-core'
import { lightsAt } from '../../src/shared/titleBar'
import type { Shots } from './shots'

// The window's shell: the rail on the ground and one card with the list, the page and the pane, in every size and system.

const size: [number, number] = [1440, 900]
/** The system's own buttons are not in the page: they are painted where they stand, for the picture only. */
const paint = (page: Page, system: 'mac' | 'windows', zoom = 1) =>
  page.evaluate(({ system, zoom, top }) => {
    const box = document.body.appendChild(document.createElement('div'))
    box.style.cssText = `position:fixed;z-index:99;display:flex;pointer-events:none;${system === 'mac' ? `left:17px;top:${top}px;gap:8px` : 'right:0;top:0'};zoom:${1 / zoom}`
    const line = 'fill="none" stroke="currentColor"'
    box.innerHTML =
      system === 'mac'
        ? ['#ff5f57', '#febc2e', '#28c840'].map((color) => `<i style="width:12px;height:12px;border-radius:50%;background:${color}"></i>`).join('')
        : [`<path d="M0 5h10" ${line}/>`, `<rect x=".5" y=".5" width="9" height="9" ${line}/>`, `<path d="M0 0l10 10M10 0L0 10" ${line}/>`].map((path) => `<i style="width:46px;height:36px;display:flex;align-items:center;justify-content:center"><svg width="10" height="10">${path}</svg></i>`).join('')
  }, { system, zoom, top: lightsAt(zoom).y + 1 })
const shot = (run: (page: Page) => Promise<unknown>, more: Shots[string] = {}, system: 'mac' | 'windows' | null = 'mac'): Shots[string] => ({
  world: 'channels',
  size,
  ...more,
  search: `${system ? `&chrome=${system}` : ''}${more.search ?? ''}`,
  run: async (page) => {
    await run(page)
    if (system) await paint(page, system, (more.settings as { zoom?: number } | undefined)?.zoom)
  },
})
const row = (page: Page) => page.getByRole('button', { name: /^Limit sign-ups/ }).first().waitFor()
const answer = (page: Page) => page.getByText('All 48 tests pass.').first().waitFor()
const still = (page: Page) => page.waitForTimeout(1200)
const listed = async (page: Page) => (await row(page), await still(page))
const opened = async (page: Page) => (await answer(page), await listed(page))
const pane = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('complementary', { name: 'Session tools' }).waitFor()
  await still(page)
}
const session = { path: '/session/cs_login' }
const bench = { world: 'workbench', path: '/session/cs_bench' }
const terminal = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the terminal' }).waitFor()
  await page.keyboard.press('Control+Backquote')
  await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor()
  await still(page)
}
const folded = { sidebar: false }

export default {
  session: shot(opened, session),
  glass: shot(opened, { ...session, search: '&wallpaper' }),
  new: shot(listed),
  /** A background picture, bold, on a see-through window. */
  background: shot(
    async (page) => {
      await listed(page)
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Horizon' }).click()
      await page.getByRole('radio', { name: 'Bold' }).or(page.getByRole('button', { name: 'Bold' })).first().click()
      await page.keyboard.press('Escape')
      await still(page)
    },
    { search: '&wallpaper' },
  ),
  inbox: shot(still, { path: '/inbox' }),
  settings: shot((page) => page.getByRole('switch', { name: 'Sounds' }).waitFor(), { path: '/settings?section=appearance' }),
  /** Nothing of the conversation is cut. */
  low: shot(opened, { ...session, size: [1280, 720] }),
  pane: shot(async (page) => (await opened(page), await pane(page)), session),
  large: shot(async (page) => (await opened(page), await pane(page), await page.getByRole('button', { name: 'Expand' }).click(), await still(page)), session),
  drawer: shot(async (page) => (await opened(page), await pane(page)), { ...session, size: [860, 760] }),
  ide: shot(
    async (page) => {
      await page.getByRole('button', { name: 'Open the editor' }).click()
      for (const name of [/^src/, /^auth/, /^login\.ts/]) await page.getByRole('treeitem', { name }).first().click()
      await page.locator('.cm-content').waitFor()
      await terminal(page)
    },
    bench,
  ),
  terminal: shot(terminal, bench),
  'terminal-large': shot(async (page) => (await terminal(page), await page.getByRole('button', { name: 'Maximize the terminal' }).click(), await still(page)), bench),
  folded: shot(async (page) => (await answer(page), await still(page)), { ...session, settings: folded }),
  narrow: shot(opened, { ...session, size: [740, 640] }),
  /** The system's buttons keep their size at every zoom: the page's own stay clear of them, and in line. */
  'zoomed-out': shot(opened, { ...session, settings: { zoom: 0.5 } }),
  'zoomed-in': shot(opened, { ...session, settings: { zoom: 1.5 } }),
  windows: shot(async (page) => (await opened(page), await pane(page)), session, 'windows'),
  browser: shot(opened, session, null),
  'browser-folded': shot(async (page) => (await answer(page), await still(page)), { ...session, settings: folded }, null),
  phone: shot(async (page) => (await answer(page), await still(page)), { ...session, size: [390, 844] }, null),
  'phone-list': shot(async (page) => (await answer(page), await page.getByRole('button', { name: 'Show sidebar' }).click(), await listed(page)), { ...session, size: [390, 844] }, null),
  /** An app window zoomed in: as narrow as a phone, with the system's buttons. */
  tiny: shot(async (page) => (await answer(page), await still(page)), { ...session, size: [600, 640] }),
  'tiny-list': shot(async (page) => (await answer(page), await page.getByRole('button', { name: 'Show sidebar' }).click(), await listed(page)), { ...session, size: [600, 640] }),
} satisfies Shots
