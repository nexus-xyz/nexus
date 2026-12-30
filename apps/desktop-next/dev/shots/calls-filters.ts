import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const calls = {
  path: '/settings?section=usage-calls',
  run: async (page: Page) => {
    await page.getByRole('table', { name: 'Calls' }).waitFor()
    await page.getByRole('button', { name: 'Older' }).waitFor()
    const table = page.getByRole('table', { name: 'Calls' })
    assert.match(await table.innerText(), /Opus 5\.6/)
    const find = page.getByRole('textbox', { name: 'Find a call by ID' })
    const download = page.getByRole('button', { name: 'Export', exact: true })
    assert.equal((await find.boundingBox())?.height, (await download.boundingBox())?.height)
  },
}

/** A call that is not there: its message stays whole, beside the field. */
const notFound = {
  ...calls,
  refused: '404',
  size: [390, 844] as [number, number],
  run: async (page: Page) => {
    await calls.run(page)
    const find = page.getByRole('textbox', { name: 'Find a call by ID' })
    await find.fill('call_nope')
    await find.press('Enter')
    const said = page.getByText('No call has this ID.')
    await said.waitFor()
    const whole = await said.evaluate((el) => {
      const box = el.getBoundingClientRect()
      return box.width > 0 && box.height > 0 && box.left >= 0 && box.right <= innerWidth && el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight
    })
    if (!whole) throw new Error('The message is cut')
  },
}

export default {
  wide: calls,
  details: {
    ...calls,
    run: async (page) => {
      const find = page.getByRole('textbox', { name: 'Find a call by ID' })
      await find.fill('call_4')
      await find.press('Enter')
      const dialog = page.getByRole('dialog')
      await dialog.getByText('The limit that stopped it').waitFor()
      assert.match(await dialog.innerText(), /Coding agents/)
      assert.match(await dialog.innerText(), /Person limit reached/)
      assert.match(await dialog.innerText(), /Month/)
      assert.match(await dialog.innerText(), /claude-opus-5-6/)
    },
  },
  middle: { ...calls, size: [860, 900] },
  phone: { ...calls, size: [390, 844] },
  'not-found': notFound,
} satisfies Shots
