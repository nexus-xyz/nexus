import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import files from './files'
import type { Shots } from './shots'

const mention = {
  world: 'channels',
  path: '/channel/general',
  run: async (page: Page) => {
    const field = page.getByRole('textbox', { name: 'Message #general' })
    await field.fill('Hi @')
    const list = page.getByRole('listbox', { name: 'People' })
    await list.waitFor()
    const first = await field.getAttribute('aria-activedescendant')
    await field.press('ArrowDown')
    const active = await field.getAttribute('aria-activedescendant')
    assert.ok(active && active !== first)
    assert.equal(active, await list.getByRole('option', { selected: true }).getAttribute('id'))
    assert.equal(await field.getAttribute('aria-controls'), await list.getAttribute('id'))
    assert.equal(await field.getAttribute('aria-autocomplete'), 'list')
  },
}
const text = {
  ...files.search,
  run: async (page: Page) => {
    await files.search.run(page)
    assert.equal(await page.getByRole('button', { name: 'Search in the text of files', pressed: true }).count(), 1)
  },
}
const size: [number, number] = [390, 844]
export default {
  mention,
  'mention-phone': { ...mention, size },
  text,
  'text-phone': { ...text, size },
} satisfies Shots
