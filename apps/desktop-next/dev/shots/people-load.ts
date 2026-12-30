import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

function people(recover: boolean) {
  return {
    path: '/settings?section=assistant',
    refused: '503',
    run: async (page: Page) => {
      let down = true
      await page.route('**/v1/orgs/members', (route) => down ? route.fulfill({ status: 503, json: { error: { message: 'Try later.' } } }) : route.continue())
      await page.reload()
      const section = page.getByRole('region', { name: 'People', exact: true })
      await section.evaluate((one) => one.scrollIntoView())
      await section.getByText("Couldn't load the members").waitFor()
      assert.equal(await section.getByText('No one to add').count(), 0)
      const retry = section.getByRole('button', { name: 'Try again' })
      await retry.waitFor()
      if (!recover) return
      down = false
      await retry.click()
      await section.getByRole('combobox', { name: 'Add a person' }).waitFor()
    },
  }
}

export default {
  'members-error': people(false),
  'members-retry': people(true),
} satisfies Shots
