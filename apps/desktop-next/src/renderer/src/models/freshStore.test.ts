import { beforeEach, expect, it, vi } from 'vitest'

const [ask, retry, openOverlay] = [vi.fn(async () => ({})), vi.fn(async () => {}), vi.fn()]
vi.mock('./change', () => ({ ask }))
vi.mock('./overlay', () => ({ openOverlay }))
vi.mock('@/services/platform', () => ({ call: retry, platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore() {} }))
const { isLost, watchStore } = await import('./freshStore')
const { useConnection } = await import('./connection')

beforeEach(() => vi.clearAllMocks())

it('asks once about a store that does not open, and makes a new one only on a yes', async () => {
  watchStore()
  useConnection.setState({ state: 'ready', error: null }, true)
  expect(openOverlay).not.toHaveBeenCalled()
  useConnection.setState({ state: 'ready', error: null, storeBroken: true }, true)
  expect(openOverlay).toHaveBeenCalledTimes(1)
  expect(ask).not.toHaveBeenCalled()
  // "Not now", and the engine says it again.
  useConnection.setState({ state: 'starting', error: null }, true)
  useConnection.setState({ state: 'ready', error: null, storeBroken: true }, true)
  expect(openOverlay).toHaveBeenCalledTimes(1)

  const [, { ask: question }] = openOverlay.mock.calls[0] as [string, { ask: { cancel: string; run(): Promise<void> } }]
  expect(question.cancel).toBe('Not now')
  await question.run()
  expect(ask).toHaveBeenCalledWith('local', 'startFreshStore', {})
  expect(retry).toHaveBeenCalledWith('local.retry')
})

it('leaves the sign-in as it is when no new store was made', async () => {
  const { askForFreshStore } = await import('./freshStore')
  askForFreshStore()
  ask.mockRejectedValueOnce(new Error('No room on the disk.'))
  const [, { ask: question }] = openOverlay.mock.calls[0] as [string, { ask: { run(): Promise<void> } }]
  await expect(question.run()).rejects.toThrow('No room on the disk.')
  expect(retry).not.toHaveBeenCalled()
})

it('knows the engine’s word for it', () => {
  expect([isLost({ code: 'store_unreadable' }), isLost(new Error('x')), isLost(null)]).toEqual([true, false, false])
})
