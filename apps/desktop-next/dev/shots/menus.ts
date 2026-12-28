import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Which way what opens from the message box goes: down from the box in the middle of a new session, up from the one at
// the foot of a session. All of them the same way, also in a short window. With `BEFORE=1` nothing is asserted: the
// pictures of how it was.

type Side = 'top' | 'bottom'
type Open = (page: Page) => Promise<void>
const check = !process.env.BEFORE

const box = (page: Page) => page.locator('[data-view]:not([inert]) [data-bottom-bar]').last()
const press = (name: string | RegExp): Open => (page) => box(page).getByRole('button', { name }).click()
const MENUS = {
  project: press('website'),
  place: press(/^(Local|Worktree)$/),
  branch: press('main'),
  model: press(/^Model: /),
  permissions: press(/^Permissions: /),
  billing: (page) => box(page).locator('[data-gauge]').click(),
  microphone: press('Choose a microphone'),
  drafts: async (page) => {
    await box(page).locator('textarea').fill('Tidy the header')
    await page.keyboard.press('ControlOrMeta+s')
    await press('Saved drafts (1)')(page)
  },
} satisfies Record<string, Open>

const opened = (page: Page) => page.locator('[data-radix-popper-content-wrapper] > [data-side]').last()

async function opens(page: Page, name: keyof typeof MENUS, side: Side) {
  await MENUS[name](page)
  const menu = opened(page)
  await menu.waitFor()
  await page.waitForTimeout(400)
  if (!check) return
  assert.equal(await menu.getAttribute('data-side'), side, `${name} opens to the wrong side`)
  const at = (await menu.boundingBox())!
  assert.ok(at.y >= 0 && at.y + at.height <= page.viewportSize()!.height, `${name} is cut by the window: ${JSON.stringify(at)}`)
}
/** Each of them in turn, shut with Escape, which gives the focus back to its button. */
async function each(page: Page, names: (keyof typeof MENUS)[], side: Side) {
  for (const name of names) {
    await opens(page, name, side)
    await page.keyboard.press('Escape')
    await opened(page).waitFor({ state: 'detached' })
  }
}

const atHome = async (page: Page) => void (await box(page).getByRole('button', { name: /^Model: / }).waitFor())
const inSession = async (page: Page) => {
  await page.getByText('All 48 tests pass.').waitFor()
  await atHome(page)
}
const session = { path: '/session/cs_login' }
const HOME = ['project', 'place', 'model', 'permissions', 'billing', 'microphone', 'drafts', 'branch'] as const
const SESSION = ['model', 'permissions', 'microphone', 'drafts'] as const

const shows = (name: keyof typeof MENUS, side: Side, where: (page: Page) => Promise<void>, more: object = {}) => ({
  ...more,
  run: async (page: Page) => {
    await where(page)
    await opens(page, name, side)
  },
})
const all = (names: readonly (keyof typeof MENUS)[], side: Side, where: (page: Page) => Promise<void>, more: object = {}) => ({
  ...more,
  run: async (page: Page) => {
    await where(page)
    await each(page, [...names], side)
  },
})
const hovers = (where: (page: Page) => Promise<void>, more: object = {}) => ({
  ...more,
  run: async (page: Page) => {
    await where(page)
    await box(page).getByRole('button', { name: /^Dictate/ }).hover()
    await page.waitForTimeout(300)
  },
})

export default {
  ...Object.fromEntries(HOME.map((name) => [`home-${name}`, shows(name, 'bottom', atHome)])),
  ...Object.fromEntries(SESSION.map((name) => [`session-${name}`, shows(name, 'top', inSession, session)])),
  'home-all': all(HOME, 'bottom', atHome),
  'home-all-short': all(HOME, 'bottom', atHome, { size: [1280, 620] }),
  'home-all-phone': all(['project', 'model', 'microphone'], 'bottom', atHome, { size: [390, 760] }),
  'session-all': all(SESSION, 'top', inSession, session),
  'session-all-short': all(SESSION, 'top', inSession, { ...session, size: [1280, 560] }),
  'home-short-project': shows('project', 'bottom', atHome, { size: [1280, 620] }),
  'home-short-model': shows('model', 'bottom', atHome, { size: [1280, 620] }),
  'home-phone-model': shows('model', 'bottom', atHome, { size: [390, 760] }),
  'home-mic-hover': hovers(atHome),
  'home-mic-hover-narrow': hovers(atHome, { size: [700, 800] }),
  'home-mic-hover-phone': hovers(atHome, { size: [390, 760] }),
  'session-mic-hover': hovers(inSession, session),
  'session-mic-hover-narrow': hovers(inSession, { ...session, size: [700, 800] }),
  'session-mic-hover-phone': hovers(inSession, { ...session, size: [390, 760] }),
  // One fill slides from row to row. In the hair between two rows, and on a line across the menu, it waits and never blinks.
  fill: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: 'Session options' }).click()
      const rows = await Promise.all([0, 3].map((at) => page.getByRole('menuitem').nth(at).boundingBox()))
      const [from, to] = rows.map((row) => row!.y + row!.height / 2) as [number, number]
      const x = rows[0]!.x + 40
      await page.mouse.move(x, from)
      await page.waitForTimeout(400)
      await page.evaluate(`(() => {
        const fill = document.querySelector('[role=menu] > .highlight')
        const seen = (window.fillSeen = [])
        const look = () => { seen.push([Math.round(fill.getBoundingClientRect().top), Number(getComputedStyle(fill).opacity)]); requestAnimationFrame(look) }
        look()
      })()`)
      for (let y = from; y < to; y++) await page.mouse.move(x, y)
      await page.waitForTimeout(300)
      const seen = await page.evaluate<[number, number][]>('window.fillSeen')
      assert.ok(seen.every(([, opacity]) => opacity === 1), 'the fill blinks between two rows')
      assert.ok(new Set(seen.map(([top]) => top)).size > 4, 'the fill jumps from row to row')
      assert.ok(Math.abs(seen.at(-1)![0] - rows[1]!.y) <= 1, 'the fill is not under the row of the pointer')
    },
  },
} satisfies Shots
