import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import writes from './writes'

function source(key: 'artifacts-add' | 'artifacts-add-session', title: string, extension: string, remove = false) {
  const shot = writes[key]
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run(page)
      const files = page.getByRole('list', { name: 'Attached files' }).filter({ visible: true })
      const shown = `${title} (source).${extension}`
      assert.equal(await files.getByRole('listitem').getAttribute('title'), shown, 'Name the source, not its internal number')
      const name = files.getByText(shown, { exact: true })
      assert.ok(await name.isVisible())
      const drop = files.getByRole('button', { name: 'Remove ' + shown, exact: true })
      assert.ok(await drop.isVisible())
      if (!remove) return
      await drop.click()
      await files.waitFor({ state: 'hidden' })
      await page.getByRole('list', { name: 'Referenced artifacts' }).getByText(title, { exact: true }).waitFor()
      const other = 'Report (draft).txt'
      await page.locator('main input[type=file]').setInputFiles({ name: other, mimeType: 'text/plain', buffer: Buffer.from('Notes') })
      await files.getByText(other, { exact: true }).waitFor()
    },
  }
}

export default {
  source: source('artifacts-add-session', 'Spend dashboard', 'txt'),
  document: source('artifacts-add', 'Launch plan', 'md'),
  remove: source('artifacts-add-session', 'Spend dashboard', 'txt', true),
} satisfies Shots
