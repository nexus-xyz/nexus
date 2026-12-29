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
/** The person may change it: everything is open, one thing is changed, and rules are suggested. */
const all = {
  path: '/settings?section=repositories',
  size: [1280, 2100] as [number, number],
  run: async (page: Page) => {
    const sent: Record<string, unknown>[] = []
    const intent: Record<string, unknown> = { enabled: true, mode: 'comment_and_check', filters: { skip_title: ['WIP'], base_branches: ['main', 'release/*'] } }
    await page.route('**/v1/robustness/review/status?*', (route) => route.fulfill({ json: {
      contract: 1, viewer: { can: { configure: true } },
      repository: { repo: new URL(route.request().url()).searchParams.get('repo'), connected: true, intent },
      effective: { headline: 'Reviews every pull request, and posts to GitHub.' },
      organization: { grants: [{ action: 'pull_review', granted: true }, { action: 'check_run', granted: false }] },
    } }))
    await page.route('**/v1/robustness/review/connect', (route) => {
      const body = route.request().postDataJSON() as Record<string, unknown>
      sent.push(body)
      if (body.config) Object.assign(intent, JSON.parse(String(body.config)))
      return route.fulfill({ json: { ok: true, repo: body.repo, drafts: body.draft_rules ? [
        { path: '.review-bot/rules/errors.md', state: 'proposed', text: '---\ntitle: Errors say what to do next\n---\nAn error message names the problem and the next step.' },
        { path: '.review-bot/rules/tests.md', state: 'proposed', text: '---\ntitle: A fix comes with a test\n---\nA pull request that fixes a bug adds a test that fails without it.' },
      ] : [] } })
    })
    await page.getByRole('button', { name: 'Review settings' }).first().click()
    await page.getByRole('button', { name: 'More options' }).click()
    await page.getByRole('switch', { name: 'Suggest fixes in GitHub' }).click()
    await page.getByRole('button', { name: 'Suggest rules' }).click()
    await page.getByText('A fix comes with a test').waitFor()
    await page.getByRole('textbox', { name: 'Skip pull requests labeled' }).fill('wip, no-review')
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await page.getByRole('status').getByText('Saved').waitFor()
    const { filters, output, ...rest } = JSON.parse(String(sent.at(-1)!.config)) as { filters: Record<string, unknown>; output: Record<string, unknown> }
    // What this page does not know of stays, and what nobody changed is not sent.
    if (JSON.stringify([filters.skip_title, filters.skip_labels, output.suggestions, Object.keys(rest)]) !== '[["WIP"],["wip","no-review"],true,[]]') throw new Error(JSON.stringify(sent.at(-1)))
  },
}
export default { wide: review, phone: { ...review, size: [390, 844] }, all, 'all-phone': { ...all, size: [390, 3000] } } satisfies Shots
