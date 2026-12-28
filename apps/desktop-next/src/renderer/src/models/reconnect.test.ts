import { expect, test, vi } from 'vitest'
import { queryClient } from '@/services/query'
import { again } from './reconnect'

const offline = Object.assign(new Error('away'), { code: 'host_offline' })

test('a read is asked until the machine that is up is connected', async () => {
  vi.useFakeTimers()
  queryClient.setQueryData(['cloud-machines'], [{ session: 's', state: 'ready' }])
  const run = vi.fn().mockRejectedValueOnce(offline).mockResolvedValue('there')
  const read = again('s', run, offline)
  await vi.advanceTimersByTimeAsync(3_000)
  await expect(read).resolves.toBe('there')
  expect(run).toHaveBeenCalledTimes(2)
  vi.useRealTimers()
})

test('a sleeping machine is not waited for', async () => {
  queryClient.setQueryData(['cloud-machines'], [{ session: 's', state: 'sleeping' }])
  const run = vi.fn()
  await expect(again('s', run, offline)).rejects.toBe(offline)
  expect(run).not.toHaveBeenCalled()
})
