import type { Page } from 'playwright-core'
import type { Stage } from './faults'
import { boardText } from './fake/whiteboard'

// Editing a whiteboard by hand (`npm run faults whiteboard editing`): in two windows, without a connection, and while an
// agent writes. The made-up Gateway refuses a board that is not written as Gateway writes it.

const BOARD = '/library?tab=yours&open=page%3Apag_board'
type Shapes = Record<string, { type: string; x?: number; y?: number; text?: string; color?: string; [field: string]: unknown }>
const shape = (page: Page, id: string) => page.locator(`[data-shape="${id}"]`)
async function until(what: string, holds: () => Promise<boolean>, ms = 25_000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((go) => setTimeout(go, 100))) if (await holds().catch(() => false)) return
  throw new Error(`Never: ${what}`)
}
const says = (page: Page, words: string) => page.getByRole('status').filter({ hasText: words }).waitFor()
const middleOf = async (page: Page, id: string) => ((box) => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 }))((await shape(page, id).boundingBox())!)
async function drag(page: Page, from: { x: number; y: number }, x: number, y: number) {
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(from.x + x, from.y + y, { steps: 5 })
  await page.mouse.up()
}
/** Where a shape is on the screen: both windows show the same part of the board. */
const near = async (page: Page, id: string, at: { x: number; y: number }) => ((now) => Math.hypot(now.x - at.x, now.y - at.y) < 2)(await middleOf(page, id))
async function write(page: Page, id: string, words: string) {
  const { x, y } = await middleOf(page, id)
  await page.mouse.dblclick(x, y)
  const field = page.getByRole('textbox', { name: 'Text' })
  await field.waitFor()
  await page.keyboard.type(words)
  await page.keyboard.press('Escape')
  await field.waitFor({ state: 'detached' })
}
const words = (page: Page, id: string, text: string) => until(`"${text}" on ${id}`, async () => (await shape(page, id).textContent())?.replace(/\s/g, '') === text.replace(/\s/g, ''))
const saved = async (base: string) => (JSON.parse(await fetch(`${base}/versions/latest/source`).then((answer) => answer.text())) as { shapes: Shapes }).shapes
async function agent(base: string, shapes: Shapes) {
  const answer = await fetch(`${base}/versions`, { method: 'POST', headers: { 'content-type': 'application/json', 'idempotency-key': `agent-${Object.keys(shapes).length}` }, body: JSON.stringify({ content: boardText({ shapes }) }) })
  if (!answer.ok) throw new Error(`The agent could not write: ${await answer.text()}`)
}

export function whiteboardTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const edit = async (page: Page) => {
    const asked = page.waitForRequest((request) => /\/v1\/pages\/pag_board\/doc$/.test(request.url()))
    await go(page, `${BOARD}&edit=1`)
    await shape(page, 'd').waitFor()
    return { page, base: (await asked).url().replace(/\/doc$/, '') }
  }
  return {
    async 'whiteboard editing: two people change one board, and each undoes only their own'({ open }) {
      const [{ page: a, base }, { page: b }] = await Promise.all([open().then(edit), open().then(edit)])
      await Promise.all([a, b].map((page) => page.getByLabel(/^Also editing/).waitFor()))
      const [e, f] = [await middleOf(a, 'e'), await middleOf(b, 'f')]
      await drag(a, e, 60, 40)
      await drag(b, f, 40, -30)
      await until('the drag of the other', async () => (await near(b, 'e', { x: e.x + 60, y: e.y + 40 })) && near(a, 'f', { x: f.x + 40, y: f.y - 30 }))
      await b.locator('[data-peer="Sam Example"]').waitFor()
      await write(b, 'e', 'They stop on a phone')
      await words(a, 'e', 'They stop on a phone')
      await a.keyboard.press('ControlOrMeta+z')
      await until('the undone drag, in both', async () => (await near(a, 'e', e)) && near(b, 'e', e))
      await words(a, 'e', 'They stop on a phone')
      if (!(await near(a, 'f', { x: f.x + 40, y: f.y - 30 }))) throw new Error('It undid what somebody else did.')
      await Promise.all([says(a, 'Saved as version'), says(b, 'Saved as version')])
      await until('one saved board', async () => ((all) => all.e!.text === 'They stop on a phone' && all.e!.x === 0)(await saved(base)))
      await a.getByRole('button', { name: 'Done' }).click()
      await a.frameLocator('iframe:not([aria-hidden=true])').getByText('They stop on a phone').waitFor()
    },
    async 'whiteboard editing: a lost connection, a reload, and back'({ open }) {
      const { page, base } = await open().then(edit)
      const at = await middleOf(page, 'e')
      await page.route(/\/v1\/pages\/[^/]+\/doc$/, (route) => (route.request().method() === 'POST' ? route.abort() : route.fallback()))
      await drag(page, at, 60, 40)
      await write(page, 'f', 'On the train')
      await says(page, 'Your edits are kept')
      await page.unrouteAll({ behavior: 'ignoreErrors' })
      await page.reload()
      await shape(page, 'd').waitFor()
      await words(page, 'f', 'On the train')
      await until('the saved board', async () => ((all) => all.f!.text === 'On the train' && all.e!.x !== 0)(await saved(base)))
    },
    async 'whiteboard editing: an agent writes a version at the same time'({ open }) {
      const { page, base } = await open().then(edit)
      const at = await middleOf(page, 'e')
      await drag(page, at, 60, 40)
      await says(page, 'Saves when you pause')
      const before = await saved(base)
      const { f: _, ...rest } = before
      await agent(base, { ...rest, e: { ...before.e!, color: 'red' }, n: { ...before.e!, y: 400, text: 'By the agent' } })
      await words(page, 'n', 'By the agent')
      await until('both in one version', async () => ((all) => all.e!.color === 'red' && all.e!.x !== 0 && !!all.n && !all.f)(await saved(base)))
      if ((await shape(page, 'f').count()) > 0) throw new Error('What the agent deleted is still there.')
    },
    async 'whiteboard editing: by keys, the clipboard and the pen, and what is made is whole'({ open }) {
      const { page, base } = await open().then(edit)
      const before = Object.keys(await saved(base)).length
      const e = await middleOf(page, 'e')
      await page.mouse.click(e.x, e.y)
      await page.keyboard.press('ControlOrMeta+c')
      await page.mouse.move(e.x + 300, e.y + 100)
      await page.keyboard.press('ControlOrMeta+v')
      await until('the copy', async () => (await page.locator('[data-shape]').count()) === before + 1)
      await page.keyboard.press('p')
      await drag(page, { x: e.x + 200, y: e.y + 140 }, 90, 20)
      await page.keyboard.press('a')
      const [a, d] = [await middleOf(page, 'a'), await middleOf(page, 'd')]
      await drag(page, a, d.x - a.x, d.y - a.y)
      // What it was drawn between goes, and so does the line.
      await page.mouse.click(d.x, d.y)
      await page.keyboard.press('Delete')
      await page.getByRole('button', { name: 'Done' }).click()
      await until('the saved board', async () => {
        const all = Object.values(await saved(base))
        return all.filter(({ type }) => type === 'stroke').length === 1 && all.filter(({ text }) => text === 'Most people stop here on a phone').length === 2 && all.length === before
      })
    },
    async 'whiteboard editing: Ask Nexus writes the words, and sends nothing'({ open }) {
      const { page } = await open().then(edit)
      const e = await middleOf(page, 'e')
      await write(page, 'e', 'Newest words')
      await page.mouse.click(e.x, e.y)
      await page.getByRole('button', { name: 'Ask Nexus' }).click()
      await page.getByRole('menuitem', { name: 'Tidy up' }).click()
      await page.getByRole('textbox').filter({ hasText: '- e: Newest words' }).waitFor()
      // The reference names the version that has them.
      await page.getByText('v2', { exact: true }).waitFor()
    },
  }
}
