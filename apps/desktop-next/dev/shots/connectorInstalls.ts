import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const installs = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const fake = (path: string, json: object) => page.route('**/v1/' + path, (route) => route.fulfill({ json }))
    await fake('slack/workspaces', { workspaces: [{ id: 'one', teamName: 'Design', state: 'active' }] })
    await fake('bots/linear/installs', { installs: [{ id: 'two', workspaceName: 'Engineering' }] })
    await fake('modules', { modules: [{ product: { slug: 'robustness' }, capability: { slug: 'review', name: 'Code review' } }] })
    await fake('policies/grants', { grants: [], grantable: { github: ['pull_review', 'issue_comment'] } })
    await page.evaluate(() => (location.hash = '#/settings?section=connector-rules'))
    await page.getByText('Design', { exact: true }).waitFor()
    await page.getByText('Engineering', { exact: true }).first().waitFor()
    await page.getByText('Review a pull request', { exact: true }).waitFor()
  },
}
export default { wide: installs, phone: { ...installs, size: [390, 844] } } satisfies Shots
