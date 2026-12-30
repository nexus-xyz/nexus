import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const people = {
  path: '/settings?section=usage-calls&view=sessions&agent=codex&via=subscription',
  run: async (page: Page) => {
    await page.getByRole('table', { name: 'Agent sessions' }).getByText('Sam Example').waitFor()
    const who = page.getByRole('combobox', { name: 'Person' })
    await who.click()
    await page.getByRole('option', { name: 'Kim Park' }).click()
    await who.getByText('Kim Park').waitFor()
    await who.click()
    await page.getByRole('option', { name: 'Ana Lima' }).waitFor()
  },
}

const full = {
  world: 'free-period',
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    await page.route('**/v1/billing', async (route) => {
      const response = await route.fetch()
      const data = await response.json()
      data.planAllowance.ai = { includedUsd: '20.00', usedUsd: '20.00', leftUsd: '0.00' }
      await route.fulfill({ response, json: data })
    })
    await page.reload()
    await page.evaluate(() => { location.hash = '/settings?section=billing' })
    const meter = page.getByRole('meter', { name: 'AI usage' }).first()
    await meter.scrollIntoViewIfNeeded()
    if (!await meter.getAttribute('aria-valuetext') || !await meter.locator('.bg-destructive').count()) throw new Error('Show the amount and the full limit')
  },
}

const copy = (fails: boolean) => ({
  world: 'unpaid-member',
  path: '/session/ch_trip',
  refused: '400',
  run: async (page: Page) => {
    await page.route('**/v1/notifications/ask-owner', (route) => route.fulfill({ status: 400, json: { error: { message: 'Try later.' } } }))
    await page.getByRole('button', { name: 'Ask an owner' }).click()
    await page.evaluate((fail) => {
      navigator.clipboard.writeText = async () => { if (fail) throw new Error('Clipboard unavailable') }
    }, fails)
    await page.getByRole('alert').getByRole('button', { name: 'Copy message' }).click()
    await page.getByText(fails ? "Couldn't copy the message" : 'Copied the message', { exact: true }).first().waitFor()
  },
})

export default {
  people,
  'people-phone': { ...people, size: [390, 844] },
  full,
  'full-phone': { ...full, size: [390, 844] },
  copied: copy(false),
  'copy-phone': { ...copy(true), size: [390, 844] },
} satisfies Shots
