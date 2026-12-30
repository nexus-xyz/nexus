import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'channels', path: '/channel/general', refused: '500' }
const failure = { status: 500, json: { code: 'server_error', message: 'Try later' } }

async function search(page: Page) {
  const query = /\/board\/search\?/
  await page.route(query, (route) => route.fulfill(failure))
  await page.getByRole('button', { name: 'Search messages' }).click()
  const field = page.getByRole('textbox', { name: 'Search messages' })
  await field.fill('redirect')
  await field.press('Enter')
  await page.getByText(/Couldn't search this workspace/).waitFor()
  await page.unroute(query)
  await field.press('Enter')
  await page.getByRole('dialog').getByRole('button', { name: /login redirect/ }).waitFor()
}

const session = /\/board\/thread-sessions\?root=/
async function failedLookup(page: Page) {
  const first = page.waitForRequest(session)
  let resume!: () => void
  const hold = new Promise<void>((resolve) => (resume = resolve))
  await page.route(session, async (route) => {
    await hold
    await route.fulfill(failure)
  })
  await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
  const pane = page.getByRole('complementary', { name: 'Thread' })
  const start = pane.getByRole('button', { name: 'Start session' })
  await first
  const offered = await start.count()
  resume()
  assert.equal(offered, 0, 'Offered a session before the lookup finished')
  await pane.getByText(/Couldn't check for a session/).waitFor()
  assert.equal(await start.count(), 0)
}

export default {
  search: { ...at, run: search },
  'search-phone': { ...at, size: [390, 844], run: search },
  thread: { ...at, run: failedLookup },
  'thread-phone': { ...at, size: [390, 844], run: failedLookup },
  retry: {
    ...at,
    run: async (page) => {
      await failedLookup(page)
      await page.unroute(session)
      const pane = page.getByRole('complementary', { name: 'Thread' })
      await pane.getByRole('button', { name: 'Try again' }).click()
      await pane.getByRole('button', { name: 'Start session' }).waitFor()
    },
  },
} satisfies Shots
