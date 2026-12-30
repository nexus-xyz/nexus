import { expect, test, vi } from 'vitest'
import { onDemand } from './onDemand'

test('shares an import in progress and retries after a failure', async () => {
  const load = vi.fn(async () => 'ready').mockRejectedValueOnce(new Error('Missing module'))
  const open = onDemand(load)
  const first = open()
  expect(open()).toBe(first)
  await expect(first).rejects.toThrow('Missing module')
  await expect(open()).resolves.toBe('ready')
  await expect(open()).resolves.toBe('ready')
  expect(load).toHaveBeenCalledTimes(2)
})
