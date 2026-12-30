import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const review = {
  path: '/settings?section=repositories',
  run: async (page: Page) => {
    await page.route('**/v1/robustness/review/status?*', (route) => route.fulfill({ json: {
      contract: 1, viewer: { can: { configure: false } },
      repository: { repo: new URL(route.request().url()).searchParams.get('repo'), connected: true, intent: { enabled: true, mode: 'shadow' } },
      effective: { headline: 'Reviews run without posting to GitHub.' },
      warnings: [
        { code: 'grant_missing', message: 'Review cannot comment on pull requests.', fix: { who: 'owner_or_admin', action: 'Allow it in the connector rules.' } },
        { code: 'no_sandbox', message: 'Deep reviews run as quick ones here.', fix: { who: 'operator', action: 'Turn on the sandbox.' } },
      ],
      organization: { grants: [{ action: 'pull_review', granted: false }] },
    } }))
    await page.getByRole('button', { name: 'Review settings' }).first().click()
    await page.getByText('Not allowed').waitFor()
    await page.getByText('You can fix this: Allow it in the connector rules.').waitFor()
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
        { path: '.review-bot/rules/tests.md', state: 'proposed', text: '---\ntitle: A fix comes with a test\n---\nA pull request that fixes a bug adds a test that fails without it. Reproduce the issue with the smallest input that fails. Use the same steps after the fix. Make sure the test checks the result, not just that the code runs. Describe any steps that need a real device.' },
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
const suggestions = (state: 'reading' | 'failed' | 'long') => ({
  path: all.path,
  run: async (page: Page) => {
    await all.run(page)
    const again = page.getByRole('button', { name: 'Suggest again' })
    const text = page.getByText(/^A pull request that fixes a bug/)
    await text.scrollIntoViewIfNeeded()
    if (state === 'long') {
      if (await text.evaluate((el) => el.scrollHeight > el.clientHeight)) throw new Error('The rule is cut short')
      return
    }
    await page.route('**/v1/robustness/review/connect', (route) => {
      if (state === 'failed') return route.fulfill({ json: { drafts_error: 'The repository did not answer.' } })
    })
    await again.click()
    if (state === 'reading') {
      if (!(await again.locator('svg').count())) throw new Error('Suggest again has no spinner')
      if (await page.getByRole('button', { name: 'Keep these' }).locator('svg').count()) throw new Error('Keep shows a spinner')
    } else {
      await page.getByText(/The repository did not answer/).waitFor()
      if (await page.getByText(/Not saved/).count()) throw new Error('A failed suggestion looked like a failed save')
      await page.getByRole('alert').filter({ hasText: "Couldn't suggest rules" }).waitFor()
    }
  },
})

const limits = (connected: boolean, correct: boolean) => ({
  path: all.path,
  run: async (page: Page) => {
    await page.route('**/v1/robustness/review/status?*', (route) => route.fulfill({ json: {
      contract: 1, viewer: { can: { configure: true } },
      repository: { repo: new URL(route.request().url()).searchParams.get('repo'), connected, intent: {} },
    } }))
    await page.getByRole('button', { name: 'Review settings' }).first().click()
    const more = page.getByRole('button', { name: 'More options' })
    await more.click()
    const files = page.getByRole('textbox', { name: 'Most files' })
    const price = page.getByRole('textbox', { name: 'Most per hour' })
    const save = page.getByRole('button', { name: connected ? 'Save' : 'Set up Review', exact: true })
    await files.fill('1500')
    await files.fill('1500x')
    await price.fill('12.501')
    await files.evaluate((input) => input.scrollIntoView({ block: 'center' }))
    if (await save.isEnabled()) throw new Error('An invalid limit can be saved')
    await page.getByText(/Enter a whole number/).waitFor()
    await page.getByText(/Enter an amount/).waitFor()
    if (!correct) return
    await more.click()
    await files.waitFor({ state: 'hidden' })
    if (await save.isEnabled()) throw new Error('A hidden invalid limit can be saved')
    await more.click()
    if ((await files.inputValue()) !== '1500x') throw new Error('The invalid limit was lost')
    await files.fill('1500')
    if (await save.isEnabled()) throw new Error('An invalid amount can be saved')
    await price.fill('12.50')
    if (!(await save.isEnabled())) throw new Error('Valid limits cannot be saved')
  },
})

export default {
  limits: limits(true, false),
  'correct-limits': limits(true, true),
  'setup-limits': limits(false, true),
  wide: review,
  phone: { ...review, size: [390, 844] },
  all,
  'all-phone': { ...all, size: [390, 3000] },
  reading: suggestions('reading'),
  'reading-phone': { ...suggestions('reading'), size: [390, 844] },
  failed: suggestions('failed'),
  'failed-phone': { ...suggestions('failed'), size: [390, 844] },
  long: suggestions('long'),
  'long-phone': { ...suggestions('long'), size: [390, 844] },
} satisfies Shots
