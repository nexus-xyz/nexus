import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import { answerDialogs, type Checks, said, until, windows } from './lab'

// Unsaved text in Files, and the Files window, in the real app.

const typed = '// only on this computer'
const edit = async (page: Page) => {
  await page.evaluate(() => void (location.hash = '/session/cs_bench'))
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: /^package\.json/ }).click()
  await page.locator('.cm-content').click()
  await page.keyboard.press('Control+Home')
  await page.keyboard.type(`${typed}\n`)
  await page.getByRole('button', { name: 'Save' }).waitFor()
}

export const files: Checks = {
  'files: quitting with unsaved text asks, Cancel keeps the app, and a reload keeps the text': {
    world: 'workbench',
    run: async ({ app, page }) => {
      await edit(page)
      await answerDialogs(app, 1)
      await app.evaluate(({ app }) => app.quit())
      await until(async () => assert.match((await said(app)).join(), /A file has unsaved changes/))
      assert.equal((await windows(app)).length, 1)
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      // The pane, the file and what was typed come back.
      await page.locator('.cm-content').getByText(typed).waitFor()
    },
  },
  'files: move to a window carries the unsaved text; closing that window asks': {
    world: 'workbench',
    run: async ({ app, page }) => {
      await edit(page)
      const opened = app.waitForEvent('window')
      await page.getByRole('button', { name: 'Move to window' }).click()
      const other = await opened
      other.setDefaultTimeout(12_000)
      await other.locator('.cm-content').getByText(typed).waitFor()
      assert.equal(await page.getByRole('complementary', { name: 'Session tools' }).count(), 0)
      await answerDialogs(app, 1)
      const close = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().find((win) => win.webContents.getURL().includes('/window/'))?.close())
      // The window tells main of its unsaved text a moment after it shows it.
      await until(async () => {
        await close()
        assert.match((await said(app)).join(), /A file has unsaved changes/)
      })
      assert.equal((await windows(app)).length, 2)
      await answerDialogs(app, 0)
      await close()
      await until(async () => assert.equal((await windows(app)).length, 1))
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      if (!(await page.locator('.cm-content').count())) await page.getByRole('treeitem', { name: /^package\.json/ }).click()
      await page.locator('.cm-content').getByText(typed).waitFor()
    },
  },
  'files: the pane says its Files is in another window, and takes it back with the text': {
    world: 'workbench',
    run: async ({ app, page }) => {
      await edit(page)
      const opened = app.waitForEvent('window')
      await page.getByRole('button', { name: 'Move to window' }).click()
      const other = await opened
      await other.locator('.cm-content').getByText(typed).waitFor()
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByText("This session's Files is in another window").waitFor()
      await page.getByRole('button', { name: 'Return Files' }).click()
      await until(async () => assert.equal((await windows(app)).length, 1))
      await page.locator('.cm-content').getByText(typed).waitFor()
    },
  },
}
