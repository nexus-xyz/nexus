import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const review = {
  path: '/settings?section=repositories',
  run: async (page: Page) => {
    await page.route('**/v1/robustness/review/status?*', (route) => route.fulfill({ json: {
      contract: 1, viewer: { can: { configure: false } },
      repository: { repo: new URL(route.request().url()).searchParams.get('repo'), connected: true, intent: { enabled: true, mode: 'shadow' } },
      effective: { headline: 'Reviews run without posting to GitHub.' },
      organization: { grants: [{ action: 'pull_review', granted: false }] },
    } }))
    await page.getByRole('button', { name: 'Review settings' }).first().click()
    await page.getByText('Not allowed').waitFor()
    if (await page.getByRole('switch', { name: 'Automatic reviews' }).isEnabled()) throw new Error('Can edit without permission')
  },
}
export default { wide: review, phone: { ...review, size: [390, 844] } } satisfies Shots
