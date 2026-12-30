import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Settings › Approvals and memory › Shared memory. The writes are pressed against the fake.

const DEPLOYS = 'Deploys go out from main, never from a branch.'
const HEADER = 'The header is shared with the docs: change both.'
const main = (page: Page) => page.getByRole('main')
const dialog = (page: Page) => page.getByRole('dialog')
const press = (scope: ReturnType<typeof main>, name: string) => scope.getByRole('button', { name, exact: true }).click()
const more = async (page: Page, of: string, what: string) => {
  await page.getByRole('button', { name: `Options for “${of.slice(0, 40)}”` }).click()
  await page.getByRole('menuitem', { name: what }).click()
}
const choose = async (page: Page, label: string, option: string) => {
  await page.getByRole('combobox', { name: label }).click()
  await page.getByRole('option', { name: option, exact: true }).click()
}
const closed = (page: Page) => dialog(page).waitFor({ state: 'hidden' })
const with_ = (run: (page: Page) => Promise<unknown>, extra: object = {}) => ({
  world: 'shared-notes',
  path: '/settings?section=shared-memory',
  run: async (page: Page) => {
    await main(page).getByText(DEPLOYS).waitFor()
    await main(page).getByText('ana/old-shop').last().waitFor()
    await run(page)
  },
  ...extra,
})

export default {
  page: with_(async () => {}),
  'page-end': with_((page) => page.getByRole('button', { name: 'Delete all' }).scrollIntoViewIfNeeded()),
  narrow: with_((page) => page.getByRole('checkbox', { name: `Select “${DEPLOYS}”` }).click(), { size: [900, 640] }),
  /** Off, as it is by default. Turned on, it is empty. */
  off: { path: '/settings?section=shared-memory', run: (page) => page.getByText('Turn it on to see and add notes.', { exact: false }).waitFor() },
  empty: {
    path: '/settings?section=shared-memory',
    run: async (page) => {
      await page.getByRole('switch', { name: 'Shared memory' }).click()
      await page.getByText('No notes yet').waitFor()
    },
  },
  old: { world: 'engine-old', path: '/settings?section=shared-memory', run: (page) => page.getByText('Update Nexus on this computer', { exact: false }).waitFor() },
  /** One place, some of its notes picked, moved to another. */
  picked: with_(async (page) => {
    await choose(page, 'Show notes for', 'acme/website')
    const note = page.getByRole('checkbox', { name: `Select “${DEPLOYS}”` })
    await note.scrollIntoViewIfNeeded()
    const top = (await note.boundingBox())!.y
    await note.click()
    await page.getByText('1 selected').waitFor()
    if (Math.abs((await note.boundingBox())!.y - top) > 1) throw new Error('Selecting the note moved its checkbox')
    assert.equal(await main(page).getByText('Use pnpm in every project').count(), 0)
  }),
  moved: with_(async (page) => {
    await choose(page, 'Show notes for', 'acme/website')
    await page.getByRole('checkbox', { name: `Select “${DEPLOYS}”` }).click()
    await page.getByRole('checkbox', { name: 'Select all notes' }).click()
    await page.getByText('2 selected').waitFor()
    await press(main(page), 'Move')
    await choose(page, 'Move to', 'ana/api-old')
    await press(dialog(page), 'Move')
    await page.getByText('Moved 2 notes to ana/api-old').waitFor()
    await main(page).getByText('No notes for acme/website').waitFor()
  }),
  /** The "All projects" filter has none of its own, while notes for repositories stay. */
  'all-projects-empty': with_(async (page) => {
    await choose(page, 'Show notes for', 'All projects')
    await page.getByRole('checkbox', { name: 'Select “Use pnpm in every project, not npm.”' }).click()
    await page.getByRole('checkbox', { name: 'Select “Ana wants short commit messages, in English.”' }).click()
    await press(main(page), 'Delete')
    await press(dialog(page), 'Delete')
    await closed(page)
    await main(page).getByText('No notes for all projects').waitFor()
  }),
  add: with_(async (page) => {
    await press(main(page), 'Add note')
    await dialog(page).getByRole('textbox', { name: 'Note' }).fill('Release notes are written in the past tense.')
    await choose(page, 'Used in', 'acme/website')
  }),
  added: with_(async (page) => {
    await press(main(page), 'Add note')
    await dialog(page).getByRole('textbox', { name: 'Note' }).fill('Release notes are written in the past tense.')
    await press(dialog(page), 'Add note')
    await closed(page)
    await main(page).getByText('Release notes are written in the past tense.').waitFor()
  }),
  /** An agent or another window changed it while the person typed: they decide which text stays. */
  'edit-changed': with_(async (page) => {
    await more(page, HEADER, 'Edit')
    const text = dialog(page).getByRole('textbox', { name: 'Note' })
    await text.fill('The header is shared with the docs and the blog.')
    const other = await page.context().newPage()
    // Each tab has a world of its own, unless it has the other's name.
    const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
    await other.addInitScript((name) => sessionStorage.setItem('nexus.tab', name), tab)
    await other.goto(page.url())
    await more(other, HEADER, 'Edit')
    await dialog(other).getByRole('textbox', { name: 'Note' }).fill('The header moved to its own package.')
    await press(dialog(other), 'Save')
    await closed(other)
    await other.close()
    await press(dialog(page), 'Save')
    await dialog(page).getByText('The header moved to its own package.').waitFor()
    await dialog(page).getByRole('button', { name: 'Replace it with mine' }).waitFor()
  }),
  edited: with_(async (page) => {
    await more(page, DEPLOYS, 'Edit')
    const text = dialog(page).getByRole('textbox', { name: 'Note' })
    await text.waitFor()
    // All of it, and not only the line of the list.
    assert.match(await text.inputValue(), /#releases/)
    await text.fill('Deploys go out on Mondays.')
    await press(dialog(page), 'Save')
    await closed(page)
    await main(page).getByText('Deploys go out on Mondays.').waitFor()
  }),
  delete: with_((page) => more(page, HEADER, 'Delete')),
  deleted: with_(async (page) => {
    await more(page, HEADER, 'Delete')
    await press(dialog(page), 'Delete')
    await closed(page)
    await main(page).getByText(HEADER).waitFor({ state: 'detached' })
    await press(main(page), 'Delete all')
    await press(dialog(page), 'Delete all')
    await closed(page)
    await main(page).getByText('No notes yet').waitFor()
  }),
  /** The notes of a repository that is gone go to where it is now. */
  reconnected: with_(async (page) => {
    page.once('dialog', (asked) => void asked.accept('/home/ana/code/api-old'))
    await press(main(page), 'Choose folder')
    await page.getByText('Moved 1 note', { exact: true }).waitFor()
    await main(page).getByText('Not found on this computer').waitFor({ state: 'detached' })
  }),
  import: with_(async (page) => {
    await press(main(page), 'Import')
    await choose(page, 'Notes for', 'acme/website (website-2)')
  }),
  imported: with_(async (page) => {
    await press(main(page), 'Import')
    await press(dialog(page), 'Import')
    await page.getByText('Imported 2 notes', { exact: true }).waitFor()
    await main(page).getByText('Prices are kept in cents, never as a float.').waitFor()
    await press(main(page), 'Import')
    await press(dialog(page), 'Import')
    await page.getByText('No new notes to import', { exact: true }).waitFor()
  }),
  export: with_((page) => press(main(page), 'Export')),
  exported: with_(async (page) => {
    await press(main(page), 'Export')
    await dialog(page).getByRole('radio', { name: 'Markdown file' }).click()
    await press(dialog(page), 'Export')
    await page.getByText('Exported 5 notes', { exact: true }).waitFor()
  }),
  'turn-off': with_(async (page) => {
    await page.getByRole('switch', { name: 'Shared memory' }).click()
    await dialog(page).getByText('Your 5 notes stay', { exact: false }).waitFor()
  }),
  'turned-off': with_(async (page) => {
    await page.getByRole('switch', { name: 'Shared memory' }).click()
    await press(dialog(page), 'Export and turn off')
    await closed(page)
    await main(page).getByText('Turn it on to see and add notes.', { exact: false }).waitFor()
    await page.getByRole('switch', { name: 'Shared memory' }).click()
    await main(page).getByText(DEPLOYS).waitFor()
  }),
  project: with_(async (page) => {
    const memory = page.getByRole('combobox', { name: 'Memory of website' })
    await memory.click()
    await page.getByRole('option', { name: 'This repository only' }).click()
    await page.getByText("Agents save and read only this repository's notes.").waitFor()
  }),
} satisfies Shots
