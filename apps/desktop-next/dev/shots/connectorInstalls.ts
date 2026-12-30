import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const installs = (retry?: 'failed' | 'again') => ({
  path: '/settings?section=appearance',
  refused: retry ? '503' : undefined,
  run: async (page: Page) => {
    const down = new Set(retry ? ['slack/workspaces', 'policies/grants'] : [])
    const fake = (path: string, json: object) => page.route('**/v1/' + path, (route) => down.delete(path) ? route.fulfill({ status: 503, json: {} }) : route.fulfill({ json }))
    await fake('slack/workspaces', { workspaces: [{ id: 'one', teamName: 'Design', state: 'active' }] })
    await fake('bots/linear/installs', { installs: [{ id: 'two', workspaceName: 'Engineering' }] })
    await fake('modules', { modules: [{ product: { slug: 'robustness' }, capability: { slug: 'review', name: 'Code review' } }] })
    await fake('policies/grants', { grants: [], grantable: { github: ['pull_review', 'issue_comment'] } })
    await page.evaluate(() => (location.hash = '#/settings?section=connector-rules'))
    if (retry) {
      const slack = page.locator('[data-anchor=slack]')
      const grants = page.locator('[data-anchor=grants]')
      await slack.getByText("Couldn't load the workspaces").waitFor()
      await grants.getByText("Couldn't load the permissions").waitFor()
      await slack.scrollIntoViewIfNeeded()
      if (retry === 'failed') return
      await slack.getByRole('button', { name: 'Try again' }).click()
      await grants.getByRole('button', { name: 'Try again' }).press('Enter')
    }
    await page.getByText('Design', { exact: true }).waitFor()
    await page.getByText('Engineering', { exact: true }).first().waitFor()
    await page.getByText('Review a pull request', { exact: true }).waitFor()
  },
})
export default { wide: installs(), phone: { ...installs(), size: [390, 844] }, failed: installs('failed'), retry: installs('again') } satisfies Shots
