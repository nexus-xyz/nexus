import type { Page } from 'playwright-core'
import custom from './custom-mcp'
import type { Shots } from './shots'

const runs = (fail: boolean, recover = false) => ({
  world: 'bots',
  path: '/',
  refused: '503',
  run: async (page: Page) => {
    let offline = fail
    const queued = { id: 'brun_queue', status: 'queued', attempt: 1, queuedAt: new Date().toISOString(), sessions: [] }
    await page.route('**/v1/bots/bot_nexus/runs?*', (route) => offline ? route.fulfill({ status: 503, json: {} }) : route.fulfill({ json: { runs: [queued] } }))
    await page.evaluate(() => { location.hash = '/nexus' })
    const region = page.getByRole('region', { name: 'Runs', exact: true })
    if (fail) {
      await region.getByRole('button', { name: 'Try again' }).waitFor()
      if (!(await region.innerText()).includes("Couldn't load runs.")) throw new Error('Missing failure message')
      if (!recover) return
      offline = false
      await region.getByRole('button', { name: 'Try again' }).click()
    }
    const row = region.getByRole('button', { name: /Waiting to start/ })
    await row.scrollIntoViewIfNeeded()
    if (!await row.isDisabled()) throw new Error('A run without a session offers to open one')
  },
})

const projects = {
  world: 'shared-notes',
  path: '/settings?section=shared-memory',
  run: async (page: Page) => {
    let offline = true
    await page.routeWebSocket(/\/engine$/, (socket) => {
      const server = socket.connectToServer()
      socket.onMessage((message) => {
        const { id, call } = JSON.parse(String(message))
        if (offline && call === 'getProjectSettings') socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'Try later.' } }))
        else server.send(message)
      })
    })
    await page.reload()
    await page.getByText("Couldn't load this setting.").first().waitFor()
    offline = false
    await page.getByRole('button', { name: 'Try again', exact: true }).first().click()
    await page.getByRole('combobox', { name: /^Memory of/ }).first().waitFor()
  },
}

const connectors = {
  ...custom.empty,
  run: async (page: Page) => {
    await custom.empty.run(page)
    const refresh = page.getByRole('main').getByRole('button', { name: 'Refresh', exact: true })
    if (!await refresh.count()) throw new Error('No way to refresh an empty catalog')
    await Promise.all([page.waitForRequest('**/v1/connectors'), refresh.click()])
  },
}

export default {
  queued: runs(false),
  failed: runs(true),
  retry: runs(true, true),
  'retry-phone': { ...runs(true), size: [390, 844] },
  projects,
  'projects-phone': { ...projects, size: [390, 844] },
  connectors,
  'connectors-phone': { ...connectors, size: [390, 844] },
} satisfies Shots
