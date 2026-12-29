import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=connector-rules'

/** The list of access for one connector, open. */
const access = (name: string, wanted: string[], size?: [number, number]) => ({
  path,
  ...(size && { size }),
  run: async (page: Page) => {
    await page.getByRole('button', { name, exact: true }).click()
    await page.getByRole('dialog', { name }).getByRole('combobox', { name: `Access to ${name}` }).click()
    await page.getByRole('option', { name: 'Off', exact: true }).waitFor()
    assert.deepEqual(await page.getByRole('option').allInnerTexts(), wanted)
  },
})

export default {
  // Only the organization connects Slack, and only a person connects Linear.
  organization: access('Slack', ['Off', 'Everyone']),
  person: access('Linear', ['Off', 'Personal accounts only']),
  both: access('GitHub', ['Off', 'Personal accounts only', 'Everyone']),
  phone: access('Slack', ['Off', 'Everyone'], [390, 844]),
} satisfies Shots
