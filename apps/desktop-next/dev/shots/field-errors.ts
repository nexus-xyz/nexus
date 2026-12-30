import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import commands from './commands'
import type { Shots } from './shots'

const command = {
  ...commands.saved,
  size: [1280, 800] as [number, number],
  run: async (page: Page) => {
    await commands.saved.run(page)
    await page.getByRole('button', { name: 'Add a command' }).click()
    const dialog = page.getByRole('dialog')
    const name = dialog.getByRole('textbox', { name: /^Name/ })
    await name.fill('Tests')
    const keys = dialog.getByRole('textbox', { name: /^Shortcut/ })
    await keys.press('ControlOrMeta+Shift+9')
    assert.match(await keys.inputValue(), /^(Ctrl Shift 9|⌘⇧9)$/)
    assert.equal(await name.getAttribute('aria-invalid'), 'true')
    assert.equal(await dialog.getByRole('alert').innerText(), 'Another command has this name.')
  },
}

const server = {
  path: '/settings?section=profile',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Submit an MCP server' }).click()
    const dialog = page.getByRole('dialog')
    const name = dialog.getByRole('textbox', { name: /^Name/ })
    await name.press('Tab')
    assert.equal(await name.getAttribute('aria-invalid'), 'true')
    assert.equal(await dialog.getByRole('alert').count(), 1)
  },
}

const size: [number, number] = [390, 844]
export default {
  command,
  'command-phone': { ...command, size },
  server,
  'server-phone': { ...server, size },
} satisfies Shots
