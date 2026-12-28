import { expect, it, vi } from 'vitest'
import type { Rest } from './api'
import type { Vendor } from './integrations'
import calls from './integrations/calls'

it('refuses to overwrite a grant that changed while the page was open', async () => {
  const put = vi.fn()
  const rest = { get: async () => ({ grants: [], grantable: { github: ['pull_review'] } }), put } as unknown as Rest
  await expect(calls['integrations.change']!({ module: 'robustness/review', connector: 'github', actions: [], before: ['pull_review'] }, rest)).rejects.toThrow('Permissions changed')
  expect(put).not.toHaveBeenCalled()
})

it('only opens the selected provider for installation', async () => {
  const start = (vendor: Vendor, page: string, site: string) => calls['integrations.start']!({ vendor }, { post: async () => ({ authorizeUrl: new URL(page, site).href }) } as unknown as Rest)
  await expect(start('linear', '/oauth/authorize?client_id=x', 'https://linear.app')).resolves.toContain('client_id=x')
  for (const [page, site] of [['/oauth/v2/authorize', 'https://slack.com'], ['/oauth/authorize', 'https://linear.app.example.com'], ['/oauth/authorize', 'http://linear.app'], ['/other', 'https://linear.app']] as const)
    await expect(start('linear', page, site)).rejects.toThrow('unavailable')
})
