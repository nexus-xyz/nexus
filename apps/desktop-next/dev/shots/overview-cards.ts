import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const ready = async (page: Page) => {
  await page.getByRole('group', { name: 'Agents working' }).getByText('1 Claude Code · 1 Codex').waitFor()
  await page.getByRole('group', { name: 'Organization budget used' }).getByText('$401.80').waitFor()
}

const retry = (again: boolean) => ({
  path: '/settings?section=account',
  refused: '503',
  run: async (page: Page) => {
    await page.route('**/v1/spend', (route) => route.fulfill({ status: 503, json: { error: { message: 'Try later.' } } }))
    await page.evaluate(() => (location.hash = '#/settings?section=overview'))
    const button = page.getByRole('group', { name: 'Spent' }).getByRole('button', { name: 'Try again' })
    await button.waitFor()
    if (!again) return
    await page.unroute('**/v1/spend')
    await button.click()
    await ready(page)
  },
})

export default {
  failed: retry(false),
  recovered: retry(true),
  setup: {
    world: 'setup-left',
    path: '/settings?section=overview',
    run: async (page) => {
      const steps = page.getByRole('region', { name: 'Finish setup' })
      await steps.getByText('1 of 3 done').waitFor()
      if (await steps.getByText('Set up any terminal').count()) throw new Error('Terminal setup is not one of the three steps')
      await page.getByRole('button', { name: 'Set up any terminal' }).waitFor()
    },
  },
  terminal: {
    world: 'accounts-four',
    path: '/settings?section=overview',
    run: async (page) => {
      await page.getByRole('button', { name: 'Set up any terminal' }).click()
      const setup = page.getByRole('region', { name: 'Set up any terminal' })
      await setup.getByRole('button', { name: 'Show steps' }).first().waitFor()
      await page.getByRole('listitem', { name: 'Claude' }).waitFor()
      await page.waitForFunction(() => {
        const box = document.querySelector('[data-anchor="terminal"]:focus')?.getBoundingClientRect()
        return box && box.top >= 0 && box.bottom <= innerHeight
      })
    },
  },
  wide: { path: '/settings?section=overview', size: [1280, 800], run: ready },
  middle: { path: '/settings?section=overview', size: [860, 900], run: ready },
  phone: { path: '/settings?section=overview', size: [390, 844], run: ready },
  sessions: {
    path: '/settings?section=overview',
    size: [390, 844],
    run: async (page) => {
      const table = page.getByRole('table', { name: 'Newest agent sessions' })
      await table.getByText('Kim Park').scrollIntoViewIfNeeded()
      const details = await table.getByRole('row').filter({ hasText: 'Kim Park' }).innerText()
      if (/^\s*·/m.test(details)) throw new Error('A session detail starts on a new line with a separator')
    },
  },
} satisfies Shots
