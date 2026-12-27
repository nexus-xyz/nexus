import { describe, expect, it, vi } from 'vitest'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'

const server = vi.hoisted(() => ({ calls: [] as string[] }))
vi.mock('@/services/core', () => ({
  newKey: () => 'k',
  core: () => ({
    request: async (name: string, { session }: { session: string }) => {
      server.calls.push(`${name} ${session}`)
      if (session === 'new') return {}
      throw new CallError('refused', 'This machine is older.', { type: 'invalid_request_error', code: 'unknown_call', message: 'This machine is older.' })
    },
  }),
}))
vi.mock('./sessions/lists', () => ({ knownSession: (id: string) => ({ server: id === 'here' ? 'local' : 'cloud', row: { where: { kind: id === 'here' ? 'local' : 'cloud' } } }) }))

const { inSession } = await import('./change')
const { isOlder, OLDER } = await import('./older')
const { queryClient } = await import('@/services/query')
const compact = (session: string) => inSession(session, 'compactSession', {})
const machine = (state: string) => queryClient.setQueryData(['cloud-machines'], [{ session: 'old', state }])

describe('a cloud machine that is older than its server', () => {
  it('is said in plain words, and not asked again until it has started again', async () => {
    machine('ready')
    await expect(compact('old')).rejects.toThrow(OLDER)
    await expect(compact('old')).rejects.toThrow(OLDER)
    expect(server.calls).toEqual(['compactSession old'])
    expect(isOlder('old', 'compactSession')).toBe(true)
    // Another call, another session.
    expect(isOlder('old', 'changeTask')).toBe(false)
    await expect(compact('new')).resolves.toEqual({})
    expect(isOlder('new', 'compactSession')).toBe(false)
    machine('ready')
    expect(isOlder('old', 'compactSession')).toBe(true)
    machine('starting')
    expect(isOlder('old', 'compactSession')).toBe(false)
  })

  it('marks nothing on this computer', async () => {
    await expect(compact('here')).rejects.toThrow('This machine is older.')
    expect(isOlder('here', 'compactSession')).toBe(false)
  })
})
