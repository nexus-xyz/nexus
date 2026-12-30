import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=appearance'
const writes = (retry = false) => ({
  path,
  refused: '400',
  run: async (page: Page) => {
    let failed = true
    await page.route('**/v1/policies/agent-writes', (route) => failed ? route.fulfill({ status: 400, json: { error: { message: 'Try later.' } } }) : route.fulfill({ json: { enabled: false } }))
    await page.evaluate(() => { location.hash = '/settings?section=connections' })
    const change = page.getByRole('switch', { name: 'Allow changes without asking in Nexus' })
    const again = page.getByRole('region', { name: 'Write approvals' }).getByRole('button', { name: 'Try again' })
    await again.scrollIntoViewIfNeeded()
    if (await change.count()) throw new Error('Expected the setting to load before editing')
    if (!retry) return
    failed = false
    await again.click()
    await page.getByRole('region', { name: 'Write approvals' }).getByText('Confirm each change in Nexus.').waitFor()
    if (await change.isChecked()) throw new Error('The switch must show the saved value')
  },
})

const unknown = {
  path: '/settings?section=connections',
  run: async (page: Page) => {
    await page.getByText('Figma', { exact: true }).first().click()
    await page.getByRole('dialog', { name: 'Figma' }).getByText(/Refresh/).waitFor()
  },
}

export default {
  failed: writes(),
  'failed-phone': { ...writes(), size: [390, 844] },
  retry: writes(true),
  'retry-phone': { ...writes(true), size: [390, 844] },
  unknown,
  'unknown-phone': { ...unknown, size: [390, 844] },
  find: {
    path,
    run: async (page) => {
      await page.getByLabel('Search settings').fill('Write approvals')
      await page.getByRole('navigation', { name: 'Settings' }).getByText('Write approvals', { exact: true }).click()
      await page.getByRole('region', { name: 'Write approvals' }).waitFor()
    },
  },
} satisfies Shots
