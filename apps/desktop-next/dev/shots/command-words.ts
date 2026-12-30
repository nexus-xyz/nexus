import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'command-words', path: '/session/cs_words' }
const tray = (page: Page) => page.getByRole('region', { name: 'Commands for you to run' })
const original = 'echo one\u200btwo'
const edited = 'echo two\u202ethree'

function send(key: boolean) {
  return async (page: Page) => {
    const sent: { command: string; expected: string }[] = []
    await page.routeWebSocket(/\/engine$/, (socket) => {
      const server = socket.connectToServer()
      socket.onMessage((message) => {
        const { call, args } = JSON.parse(String(message))
        if (call === 'changeTerminal') sent.push(args.change)
        server.send(message)
      })
    })
    await page.reload()
    const list = tray(page)
    await list.getByRole('button', { name: /echo one/ }).click()
    if (key) {
      await list.getByRole('button', { name: 'Edit', exact: true }).click()
      await list.getByRole('textbox', { name: 'Command to run' }).fill(edited)
    }
    assert.deepEqual(await list.locator('pre').allTextContents(), [key ? 'echo two⟨U+202E⟩three' : 'echo one⟨U+200B⟩two'])
    const run = list.getByRole('button', { name: 'Run', exact: true })
    await page.waitForTimeout(700)
    if (key) await run.press('Enter')
    else await run.click()
    await list.waitFor({ state: 'detached' })
    assert.equal(sent.length, 1)
    assert.equal(sent[0]!.command, key ? edited : original)
    assert.equal(sent[0]!.expected, original)
  }
}

export default {
  blank: {
    world: 'workbench',
    path: '/session/cs_asks',
    run: async (page) => {
      const list = tray(page)
      await list.getByRole('button', { name: 'Review' }).click()
      await list.getByRole('button', { name: 'Edit', exact: true }).click()
      await list.getByRole('textbox', { name: 'Command to run' }).fill(' ')
      assert.equal(await list.getByRole('button', { name: 'Run all' }).count(), 0)
    },
  },
  wrap: {
    world: 'workbench',
    path: '/session/cs_bench',
    size: [390, 844],
    run: async (page) => {
      const command = tray(page).getByText('npm publish --access public', { exact: true })
      const lines = await command.evaluate((node) => {
        const text = node.firstChild!
        const range = document.createRange()
        range.selectNodeContents(text)
        range.setStart(text, text.textContent!.indexOf('public'))
        return range.getClientRects().length
      })
      assert.equal(lines, 1, 'keep the last word together')
    },
  },
  click: { ...at, run: send(false) },
  enter: { ...at, run: send(true) },
  preview: {
    ...at,
    run: async (page) => {
      const list = tray(page)
      await list.getByRole('button', { name: /echo one/ }).click()
      await list.getByRole('button', { name: 'Edit', exact: true }).click()
      await list.getByRole('textbox', { name: 'Command to run' }).fill(edited)
      assert.ok(await list.getByRole('button', { name: /echo two⟨U\+202E⟩three/ }).count())
    },
  },
  pane: {
    ...at,
    run: async (page) => {
      await tray(page).getByRole('button', { name: 'Open Commands' }).click()
      const pane = page.getByRole('complementary', { name: 'Session tools' })
      await pane.getByRole('button', { name: 'Run', exact: true }).waitFor()
      assert.equal(await pane.locator('pre').innerText(), 'echo one⟨U+200B⟩two')
    },
  },
} satisfies Shots
