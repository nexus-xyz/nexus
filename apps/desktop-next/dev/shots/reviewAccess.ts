import type { Page } from 'playwright-core'
import review from './repoReview'
import type { Shots } from './shots'

const read = {
  ...review.wide,
  run: async (page: Page) => {
    await review.wide.run(page)
    const instructions = page.getByRole('textbox', { name: 'Review instructions' })
    if (await instructions.isEnabled() || await page.getByRole('button', { name: 'Save', exact: true }).count()) throw new Error('Expected read-only settings')
    if (!await page.getByText("You can read these review settings but can't change them.").count()) throw new Error('Read-only settings need an explanation')
  },
}

const checks = {
  path: review.wide.path,
  run: async (page: Page) => {
    await page.route('**/v1/robustness/review/status?*', (route) => route.fulfill({ json: {
      contract: 1, viewer: { can: { configure: true } },
      repository: { repo: new URL(route.request().url()).searchParams.get('repo'), connected: true, intent: { enabled: true, mode: 'comment_and_check', instructions: 'Read the tests.' } },
      organization: { grants: [{ action: 'check_run', granted: false }] },
    } }))
    await page.getByRole('button', { name: 'Review settings' }).first().click()
    const mode = page.getByRole('combobox', { name: 'On GitHub' })
    await mode.waitFor()
    const hint = page.getByText(/Nexus isn’t allowed to create checks/)
    if (!await hint.count()) throw new Error('Missing check permission hint')
    if (!await page.getByText('Review instructions', { exact: true }).count()) throw new Error('Instructions have no visible label')
    await mode.click()
    await page.getByRole('option', { name: 'Comment', exact: true }).click()
    await hint.waitFor({ state: 'detached' })
    await mode.click()
    await page.getByRole('option', { name: 'Comment and check' }).click()
    await hint.waitFor()
  },
}

export default {
  read,
  'read-phone': { ...read, size: [390, 844] },
  checks,
  'checks-phone': { ...checks, size: [390, 844] },
} satisfies Shots
