import type { Page } from 'playwright-core'
import safety from './safety'
import type { Shots } from './shots'

const check = {
  ...safety.revoked,
  run: async (page: Page) => {
    await safety.revoked.run(page)
    await page.route('**/v1/client-notices', () => {})
    const button = page.getByRole('button', { name: 'Check again' })
    await Promise.all([page.waitForRequest('**/v1/client-notices'), button.click()])
    if (await button.isEnabled()) throw new Error('Check again should wait for the current check')
    if (!await page.getByRole('button', { name: 'Download', exact: true }).isEnabled()) throw new Error('Keep Download available')
  },
}

const retry = {
  ...safety.revoked,
  run: async (page: Page) => {
    await safety.revoked.run(page)
    await page.route('**/v1/client-notices', (route) => route.fulfill({ status: 426, json: { error: { code: 'unavailable', message: 'Try later.' } } }))
    await page.getByRole('button', { name: 'Check again' }).click()
    await page.getByText("Couldn't check whether this version is supported.").waitFor()
  },
}

export default {
  retry,
  'retry-phone': { ...retry, size: [390, 844] },
  wide: { ...check, size: [1280, 844] },
  phone: { ...check, size: [390, 844] },
} satisfies Shots
