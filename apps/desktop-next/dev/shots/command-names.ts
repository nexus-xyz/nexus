import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import commands from './commands'
import seen from './seen'
import type { Shots } from './shots'

function terminal(shot: Shots[string]) {
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run!(page)
      const pane = page.getByRole('complementary', { name: 'Session tools' })
      const icon = (name: string) => pane.getByRole('button', { name, exact: true }).locator('svg').innerHTML()
      assert.notEqual(await icon('New terminal'), await icon('Add a command'))
    },
  }
}

export default {
  active: terminal(commands.active),
  clean: terminal(commands.clean),
  name: {
    ...seen['command-rename'],
    size: [1280, 800],
    run: async (page) => {
      await seen['command-rename'].run(page)
      const name = page.getByText('dev server', { exact: true })
      assert.ok(await name.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the command name is cut')
      await page.getByRole('button', { name: 'More for dev server' }).click({ trial: true })
    },
  },
} satisfies Shots
