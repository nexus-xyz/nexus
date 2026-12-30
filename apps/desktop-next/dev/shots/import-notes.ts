import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import nexus from './nexus'
import type { Shots } from './shots'

const review = {
  ...nexus['memory-import'],
  run: async (page: Page) => {
    await nexus['memory-import'].run(page)
    const text = 'I prefer a window seat on early trains and a table on longer trips. '.repeat(10).slice(0, 600)
    await page.getByRole('textbox', { name: 'Answer' }).fill(text + '\nI live in Lisbon.')
    await page.getByRole('button', { name: 'Review notes' }).click()
    const note = page.getByRole('textbox', { name: 'Note', exact: true }).first()
    assert.equal(await note.inputValue(), text)
    const fits = () => note.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight)
    assert.ok(await fits(), 'The full note should be visible without scrolling the field')
    await note.fill('I take the train.\nI prefer a window seat.')
    assert.equal(await note.inputValue(), 'I take the train.\nI prefer a window seat.')
    await note.fill(text)
    assert.ok(await fits())
  },
}

export default {
  review,
  'review-phone': { ...review, size: [390, 844] },
} satisfies Shots
