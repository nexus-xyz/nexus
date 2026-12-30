import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import artifacts from './artifacts'
import type { Shots } from './shots'

const search = {
  ...artifacts.list,
  size: [1280, 800] as [number, number],
  run: async (page: Page) => {
    await artifacts.list.run(page)
    await page.getByLabel('Search titles and people').fill('zzzz')
    assert.ok(await page.getByText('Nothing matches', { exact: true }).isVisible())
  },
}

const rewind = {
  world: 'rewind-files',
  path: '/session/cs_colors',
  run: async (page: Page) => {
    await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
      const server = socket.connectToServer()
      socket.onMessage((message) => {
        if (JSON.parse(String(message)).call !== 'rewindSessionWithFiles') server.send(message)
      })
      server.onMessage((message) => socket.send(message))
    })
    await page.reload()
    await page.getByText('The red is calmer now.').waitFor()
    await page.locator('.group\\/message').last().hover()
    await page.getByRole('button', { name: 'Rewind to here' }).last().click()
    const dialog = page.getByRole('dialog')
    await dialog.waitFor()
    assert.ok(await dialog.getByText('Checking your files…').isVisible())
  },
}

const closed = {
  world: 'closed-pull',
  path: '/session/cs_ready',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('tab', { name: 'Agents' }).click()
    const pull = page.getByRole('region', { name: 'Pull request', exact: true })
    await pull.getByText(/Keep where the person came from/).waitFor()
    await pull.getByText('Closed', { exact: true }).waitFor()
  },
}

const size: [number, number] = [390, 844]
export default {
  search,
  'search-phone': { ...search, size },
  rewind,
  'rewind-phone': { ...rewind, size },
  closed,
  'closed-phone': { ...closed, size },
} satisfies Shots
