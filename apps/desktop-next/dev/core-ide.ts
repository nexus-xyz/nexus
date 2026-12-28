import { strict as assert } from 'node:assert'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Page } from 'playwright-core'

// The steps of `npm run core:check` for the IDE, on real folders, a real git.

interface Context {
  page: Page
  project: string
  /** The folder that the open session works in. */
  tree(): string
  open(): Promise<void>
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function ideSteps({ page, project, tree, open, until }: Context) {
  const chip = page.getByRole('button', { name: /^(Open|Close) the editor$/ })
  const editor = page.getByRole('region', { name: 'Editor' })
  const readme = page.getByRole('treeitem', { name: /^README\.md/ })
  const source = async () => {
    await readme.click()
    const button = editor.getByRole('button', { name: 'Show source' })
    await button.or(editor.locator('.cm-content')).first().waitFor()
    if (await button.count()) await button.click()
    await editor.locator('.cm-content').getByText('# Bakery').waitFor()
  }
  return {
    before: {
      'opens a project in the IDE before its first session: files to read, and nothing is written': async () => {
        await chip.click()
        await source()
        await editor.locator('.cm-content').click()
        await page.keyboard.type('nothing is written')
        assert.equal(await readFile(join(project, 'README.md'), 'utf8'), '# Bakery\n')
        assert.equal(await editor.getByRole('button', { name: 'Save' }).count(), 0, 'a file can be edited before there is a session')
        await chip.click()
        await editor.waitFor({ state: 'detached' })
      },
    },
    within: {
      'the IDE of a session: git says who wrote a line, marks what changed, and saves through the engine': async () => {
        await open()
        await writeFile(join(tree(), 'README.md'), '# Bakery\nOpen at six.\n')
        await chip.click()
        await source()
        await editor.locator('.cm-line').first().click()
        await editor.getByLabel('Show blame').getByText(/^Test · \d{4}-\d\d-\d\d · First$/).waitFor()
        await editor.locator('.cm-line').nth(1).click()
        await editor.getByLabel('Show blame').getByText('Uncommitted changes').waitFor()
        await page.keyboard.press('Control+End')
        await page.keyboard.type('Closed on Monday.')
        await page.keyboard.press('Control+s')
        await until(async () => (await readFile(join(tree(), 'README.md'), 'utf8')).includes('Closed on Monday.'), 'the IDE did not save')
        await chip.click()
        await editor.waitFor({ state: 'detached' })
      },
    },
  }
}
