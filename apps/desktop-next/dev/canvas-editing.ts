import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// Editing a design or a deck on its canvas (`npm run faults canvas editing`): in two windows, by who may only read it,
// and by the page itself, which may not.

const DESIGN = '/library?tab=yours&open=page%3Apag_design'
const DECK = '/library?tab=yours&open=page%3Apag_deck'
const inside = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])').first()
const shows = (page: Page, words: string) => inside(page).getByText(words, { exact: true }).first().waitFor()
const saved = (page: Page, version: number) => page.getByRole('status').filter({ hasText: `Saved as version ${version}` }).waitFor()
async function until(what: string, holds: () => Promise<boolean>, ms = 15_000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((go) => setTimeout(go, 100))) if (await holds().catch(() => false)) return
  throw new Error(`Never: ${what}`)
}
async function drag(page: Page, words: string, x: number, y: number) {
  await page.bringToFront()
  const box = (await inside(page).getByText(words, { exact: true }).first().boundingBox())!
  await page.mouse.move(box.x + 20, box.y + 10)
  await page.mouse.down()
  await page.mouse.move(box.x + 20 + x, box.y + 10 + y, { steps: 4 })
  await page.mouse.up()
}
async function retype(page: Page, words: string, next: string) {
  await page.bringToFront()
  await inside(page).getByText(words, { exact: true }).first().dblclick()
  await page.keyboard.type(next)
  await page.keyboard.press('Enter')
}
const placeOf = (page: Page, words: string) => inside(page).getByText(words, { exact: true }).first().evaluate((part) => (part as HTMLElement).style.translate)
/** A mark on the frame's window: it is gone when the canvas loads again. */
const mark = (page: Page) => inside(page).locator('body').evaluate(() => void Object.assign(window, { mine: true }))
const isMarked = (page: Page) => inside(page).locator('body').evaluate(() => 'mine' in window)
/** The server's source of a page. The address of the server is in what the app asks. */
async function reads(page: Page) {
  const asked = page.waitForResponse((answer) => /\/v1\/pages\/[^/]+\/versions\/[^/]+\/frame/.test(answer.url()))
  return async () => (await asked).url().replace(/\/versions\/.*/, '')
}
const sourceOf = (base: string) => fetch(`${base}/versions/latest/source`).then((answer) => answer.text())

export function canvasTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const at = async (page: Page, path: string, words: string) => {
    const base = await reads(page)
    await go(page, path)
    await shows(page, words)
    return { page, base: await base() }
  }
  return {
    async 'canvas editing: the first change is kept, and the design stays where it is'({ open }) {
      const { page, base } = await at(await open(), DESIGN, 'Start')
      await mark(page)
      await drag(page, 'Start', 30, 60)
      await saved(page, 2)
      if (!(await sourceOf(base)).includes('<b style="translate: 30px 60px">Start</b>')) throw new Error(`Not in the source: ${await sourceOf(base)}`)
      if (!(await isMarked(page))) throw new Error('The canvas loaded again under the person.')
      await page.getByRole('button', { name: 'Done' }).click()
      await until('the page after Done', async () => (await placeOf(page, 'Start')) === '30px 60px')
      await page.getByRole('button', { name: 'Edit', exact: true }).waitFor()
    },
    async 'canvas editing: two people change one design at once'({ open }) {
      const [{ page: a, base }, { page: b }] = await Promise.all([at(await open(), `${DESIGN}&edit=1`, 'Start'), at(await open(), `${DESIGN}&edit=1`, 'Start')])
      await Promise.all([a, b].map((page) => page.getByLabel(/^Also editing/).waitFor()))
      await Promise.all([mark(a), mark(b)])
      await retype(a, 'Welcome to Acme', 'Hello')
      await drag(b, 'Send the links', 12, 40)
      await shows(b, 'Hello')
      await until('the other drag', async () => (await placeOf(a, 'Send the links')) === '12px 40px')
      await inside(a).getByRole('slider').focus()
      await a.bringToFront()
      for (let i = 0; i < 6; i++) await a.keyboard.press('ArrowRight')
      await until('the setting in the other window', async () => (await inside(b).getByRole('slider').inputValue()) === '30')
      await until('one saved source with all of it', async () => ((text) => ['<h1>Hello</h1>', 'translate: 12px 40px', '--gap: 30px;'].every((one) => text.includes(one)))(await sourceOf(base)))
      if (!(await isMarked(a)) || !(await isMarked(b))) throw new Error('A canvas loaded again.')
    },
    async 'canvas editing: a deck in two windows'({ open }) {
      const [{ page: a, base }, { page: b }] = await Promise.all([at(await open(), DECK, 'Where we are'), at(await open(), `${DECK}&edit=1`, 'Where we are')])
      await a.bringToFront()
      await inside(a).getByRole('button', { name: 'Move later' }).click()
      await until('the new order', async () => /data-slide="Growth"[\s\S]*data-slide="Start"[\s\S]*data-slide="Next"/.test(await sourceOf(base)))
      await shows(b, 'Forty teams')
      await retype(b, 'Forty teams', 'Fifty teams')
      await until('both changes', async () => ((text) => text.includes('<h1>Fifty teams</h1>') && text.indexOf('"Growth"') < text.indexOf('"Start"'))(await sourceOf(base)))
      await until('the words in the first window', async () => (await inside(a).locator('h1', { hasText: 'Fifty teams' }).count()) === 1)
    },
    async 'canvas editing: who reads sees what is typed, and changes nothing'({ open }) {
      const reader = await open()
      await go(reader, '/library?tab=shared&open=art_d')
      await shows(reader, 'Start')
      const { page: editor, base: page } = await at(await open(), DESIGN, 'Start')
      // Nothing is saved while the reader looks.
      await editor.route(/\/v1\/pages\/[^/]+\/versions$/, (route) => route.abort())
      await retype(editor, 'Welcome to Acme', 'Not saved yet')
      await shows(reader, 'Not saved yet')
      if ((await sourceOf(page)).includes('Not saved yet')) throw new Error('It was saved.')
      await drag(reader, 'Start', 30, 60)
      await new Promise((go) => setTimeout(go, 1_500))
      if (await reader.getByRole('button', { name: 'Done' }).count()) throw new Error('A reader edits.')
      if ((await sourceOf(page)).includes('translate')) throw new Error("A reader's change was saved.")
    },
    async 'canvas editing: a page cannot change itself'({ open }) {
      const opened = await open()
      // A script of a test counts as a press of the person. This one is not theirs.
      await opened.addInitScript(() => void Object.defineProperty(navigator, 'userActivation', { value: { isActive: false } }))
      await opened.reload()
      const { page, base } = await at(opened, `${DESIGN}&edit=1`, 'Start')
      await saved(page, 1)
      const before = await sourceOf(base)
      const at0 = before.indexOf('<h1>')
      await inside(page).locator('body').evaluate((_, place) => {
        parent.postMessage({ nexusDesign: 1, type: 'change', seq: 1, parts: [{ at: place, tag: 'h1', text: 'By itself' }], tweaks: {} }, '*')
        parent.postMessage({ nexusDesign: 1, type: 'edits', edits: [{ at: place, tag: 'h1', text: { from: 'Welcome to Acme', to: 'By itself' } }] }, '*')
      }, at0)
      await page.getByRole('status').filter({ hasText: 'The page tried to change itself' }).waitFor()
      await new Promise((go) => setTimeout(go, 2_000))
      if ((await sourceOf(base)) !== before) throw new Error('The page changed itself.')
    },
    async 'canvas editing: the window of a speaker leads the deck, and goes with it'({ open }) {
      const { page } = await at(await open(), DECK, 'Where we are')
      const [win] = await Promise.all([page.waitForEvent('popup'), inside(page).getByRole('button', { name: 'Presenter view' }).click()])
      await win.getByText('Say hello').waitFor()
      await win.keyboard.press('PageDown')
      await shows(page, 'Forty teams')
      await win.getByText('Name the two teams').waitFor()
      await inside(page).locator('body').press('ArrowRight')
      await win.getByText('End of the deck').waitFor()
      await Promise.all([win.waitForEvent('close'), page.reload()])
    },
  }
}
