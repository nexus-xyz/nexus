import { beforeEach, expect, it, vi } from 'vitest'

const seen = vi.hoisted(() => ({ calls: [] as string[], made: 0, gone: [] as string[], refuse: '', files: [] as string[] }))
vi.mock('@/services/platform', () => ({ call: async (method: string) => (method === 'ask.start' ? `ch_${++seen.made}` : {}), platform: () => ({ has: {} }) }))
vi.mock('@/models/change', () => ({
  ask: async (_: string, name: string, { session }: { session: string }) => {
    seen.calls.push(`${name} ${session}`)
    const code = seen.gone.includes(session) ? 'session_not_found' : seen.refuse
    if (code) throw Object.assign(new Error(code), { code })
  },
}))
vi.mock('@/features/composer', () => ({ upload: async () => ({ ids: [], files: [], sent: () => seen.files.push('sent') }), uploadAgain: () => {} }))
vi.mock('./choices', () => ({ sentWith: () => ({}) }))
const { startWithoutProject } = await import('./start')

beforeEach(() => Object.assign(seen, { calls: [], gone: [], refuse: '', files: [] }))

it('a session whose first message was refused takes the next try, unless the person deleted it', async () => {
  seen.refuse = 'not_now'
  expect(await startWithoutProject('ask', 'hello', undefined, undefined)).toBeUndefined()
  expect(seen.files).toEqual([])
  seen.refuse = ''
  seen.gone = ['ch_1']
  expect(await startWithoutProject('ask', 'hello', undefined, undefined)).toBe('ch_2')
  expect(seen.calls).toEqual(['sendSessionMessage ch_1', 'sendSessionMessage ch_1', 'sendSessionMessage ch_2'])
  // Only the files that went leave the box.
  expect(seen.files).toEqual(['sent'])
})
