import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const prefix = {
  path: '/settings?section=projects&row=worktrees',
  run: async (page: Page) => {
    const input = page.getByRole('textbox', { name: 'Branch name prefix' })
    await input.fill('review-')
    await input.press('Enter')
    await page.getByRole('button', { name: 'Save', exact: true }).waitFor({ state: 'detached' })
    if (!await input.evaluate((el) => el === document.activeElement)) throw new Error('Saving replaced the focused field')
    await page.getByText('Saved', { exact: true }).first().waitFor()
  },
}

const setup = {
  path: '/project/pr_docs?tab=setup',
  refused: '400',
  run: async (page: Page) => {
    await page.route('**/v1/projects/pr_docs/setup/check', (route) => route.fulfill({ status: 400, json: { error: { message: 'Try later.' } } }))
    await page.getByRole('button', { name: 'Check again' }).click()
    await page.getByText(/Not saved|Couldn't check/).first().waitFor()
    if (await page.getByText(/Not saved/).count()) throw new Error('A check looks like a save')
  },
}

const poll = {
  world: 'workbench',
  path: '/session/cs_bench',
  run: async (page: Page) => {
    let hold = false
    let requested = false
    await page.routeWebSocket(/\/engine$/, (socket) => {
      const server = socket.connectToServer()
      socket.onMessage((message) => {
        if (hold && JSON.parse(String(message)).call === 'getSessionConnection') requested = true
        else server.send(message)
      })
    })
    await page.clock.install()
    await page.reload()
    const box = page.getByPlaceholder('Reply to the agent')
    await box.fill('/status')
    await box.press('Escape')
    await box.press('Enter')
    await page.getByRole('heading', { name: /^Connection.*Now/ }).waitFor()
    const refresh = page.getByRole('button', { name: 'Refresh', exact: true })
    hold = true
    await page.clock.fastForward(16_000)
    await page.clock.fastForward(100)
    if (!requested) throw new Error('No background refresh')
    if (await refresh.isDisabled()) throw new Error('Background refresh took over the button')
    await refresh.click()
    await refresh.and(page.locator(':disabled')).waitFor()
  },
}

export default {
  prefix,
  'prefix-phone': { ...prefix, size: [390, 844] },
  setup,
  'setup-phone': { ...setup, size: [390, 844] },
  poll,
  'poll-phone': { ...poll, size: [390, 844] },
} satisfies Shots
