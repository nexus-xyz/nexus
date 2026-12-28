import { expect, it, vi } from 'vitest'
import type { Rest } from './api'
import calls from './integrations/calls'

it('refuses to overwrite a grant that changed while the page was open', async () => {
  const put = vi.fn()
  const rest = { get: async () => ({ grants: [], grantable: { github: ['pull_review'] } }), put } as unknown as Rest
  await expect(calls['integrations.change']!({ module: 'robustness/review', connector: 'github', actions: [], before: ['pull_review'] }, rest)).rejects.toThrow('Permissions changed')
  expect(put).not.toHaveBeenCalled()
})

it('only opens the selected provider for installation', async () => {
  const rest = { post: async () => ({ authorizeUrl: 'https://linear.app/oauth/authorize?example' }) } as unknown as Rest
  await expect(calls['integrations.start']!({ vendor: 'slack' }, rest)).rejects.toThrow('unavailable')
  await expect(calls['integrations.start']!({ vendor: 'linear' }, rest)).resolves.toContain('linear.app')
})
