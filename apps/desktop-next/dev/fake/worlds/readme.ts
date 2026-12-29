import { CLOUD, running, session, text, thinking, tool, turn } from '../data'
import { cloudStart, start, type World } from '../world'
import { four } from '../accounts'

// The day in the pictures of the repository's README (dev/readme.ts): a small shop, and an agent that fixes a flaky test.

const PAYS = (wait: string) => `import { expect, test } from './harness'

test('pays and gets a receipt', async ({ page }) => {
  await page.goto('/checkout')
  await page.fill('#card', '4242 4242 4242')
  await page.click('text=Pay')
  ${wait}
  await expect(page).toHaveTitle('Thank you')
})
`
const SLEEP = 'await page.waitForTimeout(100)'
const ORDER = "await page.waitForResponse('/api/orders')"
const CONFIG = (retries: number) => `export default {
  testDir: 'src',
  retries: ${retries},
  workers: 4,
}
`

export default {
  ...four,
  cloud: {
    ...four.cloud,
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: [{ id: 'pr_docs', name: 'docs-site', org: 'org_acme' }],
    sessions: [
      session('cs_quick', 'Rewrite the quickstart', { project: 'pr_docs', where: CLOUD, minutes: 70 }, turn('Make the quickstart shorter', text('It is four steps now.'))),
      session('cs_search', 'Index the API pages', { project: 'pr_docs', where: CLOUD, minutes: 3, agent: 'codex', model: 'gpt-5-codex' }, running('Index the API pages', tool('Bash', { command: 'npm run index' }))),
    ],
    start: cloudStart(['pr_docs']),
  },
  local: {
    ...four.local,
    projects: [
      { id: 'pr_shop', name: 'storefront', org: 'org_acme' },
      { id: 'pr_pay', name: 'payments-api', org: 'org_acme' },
    ],
    start: start(['pr_shop', 'pr_pay']),
    sessions: [
      session(
        'cs_flaky',
        'Fix the flaky checkout test',
        { project: 'pr_shop', minutes: 4 },
        turn(
          'The checkout test fails about one run in ten on CI. Find out why and fix it.',
          text("I'll read the test first, then run it a few times to see the failure."),
          thinking('It sleeps for a fixed time. A slow runner needs longer.'),
          tool('Read', { file_path: 'src/checkout.test.ts' }, PAYS(SLEEP)),
          tool('Bash', { command: 'npm test -- checkout --repeat 20' }, '18 passed, 2 failed'),
          text('The test sleeps a fixed 100 ms after it pays. On a slow runner the order lands later, so I wait for the order itself.'),
          tool('Edit', { file_path: 'src/checkout.test.ts', old_string: SLEEP, new_string: ORDER }, 'The file was updated.'),
          tool('Edit', { file_path: 'playwright.config.ts', old_string: 'retries: 2', new_string: 'retries: 0' }, 'The file was updated.'),
          tool('Bash', { command: 'npm test -- checkout --repeat 200' }, '200 passed'),
          text('Fixed. The test now waits for the order, and **200 of 200 runs pass**. CI no longer needs its two retries, so I took them out.'),
        ),
        {
          workspace: {
            files: {
              'src/checkout.test.ts': { text: PAYS(ORDER), was: PAYS(SLEEP) },
              'playwright.config.ts': { text: CONFIG(0), was: CONFIG(2) },
              'README.md': { text: '# Storefront\n\nRun the tests with `npm test`.\n', was: '# Storefront\n' },
              'package.json': { text: '{ "name": "storefront" }\n', was: '{ "name": "storefront" }\n', git: 'tracked' },
            },
          },
        },
      ),
      session('cs_dark', 'Add dark mode to Settings', { project: 'pr_shop', minutes: 1, agent: 'codex', model: 'gpt-5-codex' }, running('Add dark mode to Settings', tool('Bash', { command: 'npm run build' }))),
      session('cs_cart', 'Review the cart page', { project: 'pr_shop', minutes: 60 }, turn('Review the cart page', text('Two small things.'))),
      session('cs_hooks', 'Retry failed webhooks', { project: 'pr_pay', minutes: 2, agent: 'opencode', model: 'anthropic/claude-sonnet-5.6' }, running('Retry failed webhooks', tool('Bash', { command: 'cargo test webhooks' }))),
      session('cs_tokio', 'Upgrade tokio', { project: 'pr_pay', minutes: 120, agent: 'codex', model: 'gpt-5-codex' }, turn('Upgrade tokio', text('Done.'))),
    ],
  },
} satisfies World
