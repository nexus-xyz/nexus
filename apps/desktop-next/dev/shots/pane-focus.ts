import type { Page } from 'playwright-core'
import commands from './commands'
import files from './files'
import type { Shots } from './shots'

const rename = {
  ...commands.history,
  run: async (page: Page) => {
    await commands.history.run(page)
    for (const key of ['Escape', 'Enter']) {
      await page.getByRole('button', { name: 'More for npm test -- auth' }).click()
      await page.getByRole('menuitem', { name: 'Rename' }).click()
      const field = page.getByRole('textbox', { name: 'Command name' })
      await field.fill('Check login')
      await field.press(key)
      const name = key === 'Escape' ? 'npm test -- auth' : 'Check login'
      await page.getByRole('button', { name, exact: true, expanded: true }).and(page.locator(':focus')).waitFor()
    }
  },
}

const close = {
  ...files.tree,
  run: async (page: Page) => {
    await files.tree.run(page)
    await page.getByRole('treeitem', { name: /^README.md/ }).click()
    const tabs = page.getByRole('tablist', { name: 'Open files' })
    const readme = tabs.getByRole('tab', { name: 'README.md' })
    await readme.dblclick()
    await page.keyboard.press('Control+p')
    await page.getByRole('combobox', { name: 'File name' }).fill('login.ts')
    await page.keyboard.press('Enter')
    const login = tabs.getByRole('tab', { name: 'login.ts' })
    await login.press('Delete')
    await login.waitFor({ state: 'detached' })
    await readme.and(page.locator(':focus')).waitFor()
  },
}

const size: [number, number] = [390, 844]
export default {
  rename,
  'rename-phone': { ...rename, size },
  close,
  'close-phone': { ...close, size },
} satisfies Shots
