import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// Editing a page by hand, in two windows on one made-up server (`npm run faults page editing`): what one types the
// other has, and nothing a person typed is lost.

const PAGE = '/library?tab=yours&open=page%3Apag_art_3'
const source = (page: Page) => page.getByRole('textbox', { name: 'Page source' })
/** The text in the editor, without the names of the others in it. */
const textOf = (page: Page) =>
  page.evaluate(() =>
    Array.from(document.querySelectorAll('[aria-label="Page source"] .cm-line'), (line) => {
      const copy = line.cloneNode(true) as Element
      copy.querySelectorAll('.cm-ySelectionCaret').forEach((one) => one.remove())
      return copy.textContent
    }).join('\n'),
  )
async function until(what: string, holds: () => Promise<boolean>, ms = 15_000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((go) => setTimeout(go, 100))) if (await holds()) return
  throw new Error(`Never: ${what}`)
}
const has = (page: Page, ...words: string[]) => until(`"${words.join('" and "')}" in the editor`, async () => ((text) => words.every((word) => text.split(word).length === 2))(await textOf(page)))
const says = (page: Page, words: string | RegExp) => page.getByRole('status').filter({ hasText: words }).waitFor()
/** The page beside the editor, or alone, as readers see it. */
const shows = (page: Page, words: string) => page.frameLocator('iframe[title="Spend dashboard"]:not([aria-hidden=true])').getByText(words).first().waitFor()
async function type(page: Page, where: 'start' | 'end', words: string) {
  await source(page).click()
  await page.keyboard.press(where === 'start' ? 'ControlOrMeta+Home' : 'ControlOrMeta+End')
  await page.keyboard.type(words)
}
async function cable(page: Page) {
  const wire = await page.context().newCDPSession(page)
  return (offline: boolean) => wire.send('Network.emulateNetworkConditions', { offline, latency: 0, downloadThroughput: -1, uploadThroughput: -1 })
}

export function editingTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const edit = async (page: Page) => {
    await go(page, `${PAGE}&edit=1`)
    await source(page).waitFor()
    return page
  }
  const two = async ({ open }: Stage) => Promise.all([open().then(edit), open().then(edit)])
  return {
    async 'page editing: two windows have one text, and it is saved once'(stage) {
      const { open } = stage
      const one = await open()
      await go(one, PAGE)
      await one.getByRole('button', { name: 'Edit', exact: true }).click()
      const [a, b] = [one, await open().then(edit)]
      await type(a, 'start', '<p>From one</p>')
      await has(b, 'From one')
      await type(b, 'end', '<p>From two</p>')
      await has(a, 'From one', 'From two')
      // Before anything is saved, the page itself has it.
      await shows(b, 'From one')
      await shows(a, 'From two')
      await a.getByLabel('Also editing: Sam Example').waitFor()
      await Promise.all([says(a, /Saved as version \d/), says(b, /Saved as version \d/)])
      await a.getByRole('button', { name: 'Done' }).click()
      await shows(a, 'From two')
      await source(a).waitFor({ state: 'detached' })
      await b.getByLabel(/^Also editing/).waitFor({ state: 'detached' })
    },
    async 'page editing: a lost connection, and back'(stage) {
      const [a, b] = await two(stage)
      const offline = await cable(a)
      await offline(true)
      await type(a, 'start', '<p>On the train</p>')
      await says(a, 'Your edits are kept')
      await type(b, 'end', '<p>At the desk</p>')
      await new Promise((go) => setTimeout(go, 1_500))
      if ((await textOf(b)).includes('train')) throw new Error('It was not offline.')
      await offline(false)
      await Promise.all([has(a, 'On the train', 'At the desk'), has(b, 'On the train', 'At the desk')])
      await Promise.all([says(a, 'Saved as version'), says(b, 'Saved as version')])
      await a.reload()
      await source(a).waitFor()
      await has(a, 'On the train', 'At the desk')
    },
    async 'page editing: an agent writes a version at the same time'(stage) {
      const page = await stage.open()
      const asked = page.waitForRequest((request) => /\/v1\/pages\/pag_art_3\/doc$/.test(request.url()))
      await edit(page)
      const request = await asked
      await type(page, 'end', '<p>Mine</p>')
      await says(page, 'Saves when you pause')
      const base = request.url().replace(/\/doc$/, '')
      const now = await fetch(`${base}/versions/latest/source`).then((answer) => answer.text())
      const answer = await fetch(`${base}/versions`, { method: 'POST', headers: { 'content-type': 'application/json', 'idempotency-key': 'agent-1' }, body: JSON.stringify({ content: now.replace('November 2026', 'December 2026') }) })
      if (!answer.ok) throw new Error(`The agent could not write: ${answer.status}`)
      await has(page, 'Mine', 'December 2026')
      await says(page, 'Saved as version')
      const last = await fetch(`${base}/versions/latest/source`).then((answer) => answer.text())
      if (!last.includes('<p>Mine</p>') || !last.includes('December 2026')) throw new Error(`The version has not both: ${last}`)
    },
    async 'page editing: a reload loses nothing, also what never went out'(stage) {
      const page = await stage.open().then(edit)
      await type(page, 'start', '<p>Just now</p>')
      await page.reload()
      await source(page).waitFor()
      await has(page, 'Just now')
      await page.route(/\/v1\/pages\/[^/]+\/doc$/, (route) => (route.request().method() === 'POST' ? route.abort() : route.fallback()))
      await type(page, 'end', '<p>Never sent</p>')
      await says(page, 'Your edits are kept')
      await page.unrouteAll({ behavior: 'ignoreErrors' })
      await page.reload()
      await source(page).waitFor()
      await has(page, 'Just now', 'Never sent')
      await says(page, 'Saved as version')
      await page.getByRole('button', { name: 'Done' }).click()
      await shows(page, 'Never sent')
    },
  }
}
