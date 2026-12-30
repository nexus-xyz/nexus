import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

function remove(allFail: boolean) {
  return async (page: Page) => {
    const restored: string[] = []
    await page.routeWebSocket(/\/engine$/, (socket) => {
      const server = socket.connectToServer()
      socket.onMessage((message) => {
        const { id, call, args } = JSON.parse(String(message))
        if (call === 'changeTerminal' && args.change.kind === 'restore') restored.push(args.terminal)
        if (call === 'closeTerminal' && (allFail || args.terminal !== 'tm_tag')) {
          socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'Please try again.' } }))
          return
        }
        server.send(message)
      })
    })
    await page.reload()
    const decline = page.getByRole('button', { name: 'Decline all' })
    await decline.click()
    await decline.waitFor({ state: 'detached' })
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('tab', { name: /^Commands/ }).click()
    await page.getByRole('tab', { name: 'History' }).click()
    await page.getByRole('button', { name: 'Delete declined' }).click()
    const button = page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true })
    if (allFail) await button.press('Enter')
    else await button.click()
    const notices = page.getByRole('region', { name: 'Notifications (F8)' })
    await notices.getByText("Couldn't remove every command").waitFor()
    const undo = notices.getByRole('button', { name: 'Undo' })
    if (allFail) {
      assert.equal(await notices.getByText(/commands? removed/).count(), 0)
      assert.equal(await undo.count(), 0)
    } else {
      assert.ok(await notices.getByText('1 command removed', { exact: true }).isVisible())
      await undo.click()
      await page.waitForTimeout(300)
      assert.deepEqual(restored, ['tm_tag'])
    }
  }
}

const at = { world: 'workbench', path: '/session/cs_asks' }
export default {
  some: { ...at, run: remove(false) },
  none: { ...at, run: remove(true) },
} satisfies Shots
