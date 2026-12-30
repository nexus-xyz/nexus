import assert from 'node:assert/strict'
import type { Shots } from './shots'

const at = { world: 'session-header', path: '/session/cs_header' }

export default {
  jump: {
    ...at,
    run: async (page) => {
      await page.getByText('All links work.').waitFor()
      await page.getByRole('button', { name: 'Jump to a message' }).click()
      const menu = page.getByRole('menu')
      await menu.getByRole('menuitem', { name: /^Compare the notes/ }).waitFor()
      const labels = await menu.getByRole('menuitem').allTextContents()
      assert.deepEqual(labels.slice(0, -1), ['notes.csv', 'Notes'])
      assert.ok((await menu.boundingBox())!.width <= 320)
    },
  },
  title: {
    ...at,
    run: async (page) => {
      await page.getByText('All links work.').waitFor()
      await page.keyboard.press('F2')
      const title = page.getByRole('textbox', { name: 'Session title' })
      await title.fill('Notes')
      for (const key of ['Enter', 'Escape']) {
        await title.dispatchEvent('keydown', { key, isComposing: true })
        assert.ok(await title.isVisible(), `${key} ended the rename during composition`)
      }
      assert.equal(await title.inputValue(), 'Notes')
    },
  },
} satisfies Shots
