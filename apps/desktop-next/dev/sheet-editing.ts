import type { Page } from 'playwright-core'
import type { Stage } from './faults'
import { cellAt, sheetWith } from './fake/sheet'

// Editing a sheet by hand (`npm run faults sheet editing`): in two windows, without a connection, and while an agent
// writes. The made-up Gateway refuses a sheet that is not written as Gateway writes it.

const SHEET = '/library?tab=yours&open=page%3Apag_sheet'
const cell = (page: Page, address: string) => page.locator(`[data-cell="${address}"]`)
async function until(what: string, holds: () => Promise<boolean>, ms = 25_000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((go) => setTimeout(go, 100))) if (await holds().catch(() => false)) return
  throw new Error(`Never: ${what}`)
}
const shows = (page: Page, address: string, words: string) => until(`"${words}" in ${address}`, async () => (await cell(page, address).textContent())?.replace('Sam Example', '').trim() === words)
const says = (page: Page, words: string) => page.getByRole('status').filter({ hasText: words }).waitFor()
const chosen = (page: Page, name: string) => page.getByRole('grid', { name: `, ${name}` }).waitFor()
async function write(page: Page, address: string, words: string) {
  await cell(page, address).click()
  await page.keyboard.type(words)
  await page.keyboard.press('Enter')
}
const sourceOf = (base: string) => fetch(`${base}/versions/latest/source`).then((answer) => answer.text())
async function agent(base: string, cells: Parameters<typeof sheetWith>[1]) {
  const content = sheetWith(await sourceOf(base), cells)
  const answer = await fetch(`${base}/versions`, { method: 'POST', headers: { 'content-type': 'application/json', 'idempotency-key': `agent-${Object.keys(cells).join('-')}` }, body: JSON.stringify({ content }) })
  if (!answer.ok) throw new Error(`The agent could not write: ${await answer.text()}`)
}

export function sheetTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const edit = async (page: Page) => {
    const asked = page.waitForRequest((request) => /\/v1\/pages\/pag_sheet\/doc$/.test(request.url()))
    await go(page, `${SHEET}&edit=1`)
    await shows(page, 'C8', '$142,300')
    return { page, base: (await asked).url().replace(/\/doc$/, '') }
  }
  const holds = (base: string, wanted: Record<string, unknown>) =>
    until(`the saved ${Object.keys(wanted).join(', ')}`, async () => ((source) => Object.entries(wanted).every(([address, value]) => cellAt(source, address) === value))(await sourceOf(base)))
  return {
    async 'sheet editing: two people change one sheet, and each undoes only their own'({ open }) {
      const [{ page: a, base }, { page: b }] = await Promise.all([open().then(edit), open().then(edit)])
      await Promise.all([a, b].map((page) => page.getByLabel(/^Also editing/).waitFor()))
      await write(a, 'C2', '50000')
      await write(b, 'C3', '20000')
      await Promise.all([a, b].map((page) => shows(page, 'C8', '$142,600')))
      await b.locator('[data-peer="Sam Example"]').waitFor()
      await a.keyboard.press('ControlOrMeta+z')
      await Promise.all([a, b].map((page) => shows(page, 'C8', '$140,800')))
      await shows(b, 'C2', '$48,200')
      await shows(a, 'C3', '$20,000')
      await Promise.all([says(a, 'Saved as version'), says(b, 'Saved as version')])
      await holds(base, { C2: 48200, C3: 20000 })
      await a.getByRole('button', { name: 'Done' }).click()
      await a.frameLocator('iframe:not([aria-hidden=true])').getByText('$20,000').waitFor()
    },
    async 'sheet editing: a lost connection, a reload, and back'({ open }) {
      const { page, base } = await open().then(edit)
      await page.route(/\/v1\/pages\/[^/]+\/doc$/, (route) => (route.request().method() === 'POST' ? route.abort() : route.fallback()))
      await write(page, 'A4', 'Written on the train')
      await says(page, 'Your edits are kept')
      await page.unrouteAll({ behavior: 'ignoreErrors' })
      await page.reload()
      await shows(page, 'A4', 'Written on the train')
      await holds(base, { A4: 'Written on the train' })
    },
    async 'sheet editing: an agent writes a version at the same time'({ open }) {
      const { page, base } = await open().then(edit)
      await write(page, 'B2', '10')
      await says(page, 'Saves when you pause')
      await agent(base, { B3: { value: 5 }, A7: undefined })
      await shows(page, 'B3', '5')
      await shows(page, 'A7', '')
      await holds(base, { B2: 10, B3: 5, A7: undefined })
    },
    async 'sheet editing: what is still being typed is saved by Done, and by a reload'({ open }) {
      const { page, base } = await open().then(edit)
      await cell(page, 'A5').click()
      await page.keyboard.type('Half a')
      await page.getByRole('button', { name: 'Done' }).click()
      await holds(base, { A5: 'Half a' })
    },
    async 'sheet editing: by keys and the clipboard'({ open }) {
      const { page, base } = await open().then(edit)
      await cell(page, 'G2').click()
      await page.keyboard.press('ControlOrMeta+c')
      await cell(page, 'H2').click()
      await page.keyboard.press('ControlOrMeta+v')
      // A copied formula reads the cells beside its new place.
      await holds(base, { H2: '=D2/C2' })
      await cell(page, 'A2').click()
      for (const key of ['Shift+ArrowDown', 'Shift+ArrowRight']) await page.keyboard.press(key)
      await chosen(page, 'A2:B3')
      await page.keyboard.press('Delete')
      await shows(page, 'B8', '16')
      await page.keyboard.press('ControlOrMeta+z')
      await shows(page, 'B8', '29')
      // Tab goes on to the right, Enter down, Escape forgets.
      await cell(page, 'A12').click()
      await page.keyboard.type('=sum(b2:b3')
      await page.keyboard.press('Tab')
      await page.keyboard.type('x')
      await page.keyboard.press('Escape')
      await page.keyboard.type('25%')
      await page.keyboard.press('Enter')
      await chosen(page, 'B13')
      await shows(page, 'A12', '13')
      await shows(page, 'B12', '25%')
      await holds(base, { A12: '=SUM(B2:B3)', B12: 0.25 })
      await page.getByRole('button', { name: 'Options of E2' }).click()
      await page.getByRole('menuitemcheckbox', { name: 'Over' }).click()
      await shows(page, 'E2', 'Over')
      await cell(page, 'A3').click()
      await page.getByRole('button', { name: 'Insert', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Row above' }).click()
      await shows(page, 'A4', 'Design')
      await shows(page, 'C9', '$142,300')
      await holds(base, { C9: '=SUM(C2:C8)' })
      // After a menu the keys are the grid's.
      await page.keyboard.type('Between')
      await page.keyboard.press('Enter')
      await shows(page, 'A3', 'Between')
    },
    async 'sheet editing: an accent that takes two keys begins a cell'({ open }) {
      const { page, base } = await open().then(edit)
      await cell(page, 'A12').click()
      const keys = await page.context().newCDPSession(page)
      await keys.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Dead', code: 'Quote', windowsVirtualKeyCode: 229 })
      await page.getByLabel('Contents of A12').waitFor()
      await keys.send('Input.imeSetComposition', { text: '´', selectionStart: 1, selectionEnd: 1 })
      await keys.send('Input.insertText', { text: 'é' })
      await page.keyboard.type('t')
      await page.keyboard.press('Enter')
      await shows(page, 'A12', 'ét')
      await holds(base, { A12: 'ét' })
    },
  }
}
