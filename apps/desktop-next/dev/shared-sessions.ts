import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// A session that somebody shared: what is in it, and a copy of one's own (`npm run faults shared sessions`).

const at = (id: string) => `/library?tab=shared&open=${id}`

export function sharedSessionTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  return {
    async 'shared sessions: Continue opens a copy, and only where the author allows it'({ open }) {
      const page = await open()
      const copies: string[] = []
      page.on('request', (request) => request.method() === 'POST' && /\/continue$/.test(request.url()) && copies.push(request.url()))
      await go(page, at('art_out'))
      await page.getByText('Pick the day last').waitFor()
      if (await page.getByRole('button', { name: 'Continue', exact: true }).count()) throw new Error('It offers a copy that the author does not allow.')
      await go(page, at('art_run'))
      await page.getByText('goes to the queue after the reply').waitFor()
      await page.getByRole('button', { name: 'Continue', exact: true }).click()
      await page.waitForURL(/\/sessions?\//)
      if (copies.length !== 1 || !copies[0]!.includes('art_run')) throw new Error(`Copies: ${copies.join(', ')}`)
    },
    async 'shared sessions: an old version leads to the newer one'({ open }) {
      const page = await open()
      await go(page, at('art_chat'))
      await page.getByRole('button', { name: 'Open version 2' }).click()
      await page.getByText('The fix is out since today.').waitFor()
      if (await page.getByText('There is a newer version.').count()) throw new Error('The newest says that there is a newer one.')
    },
  }
}
