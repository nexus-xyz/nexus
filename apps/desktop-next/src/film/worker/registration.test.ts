import { expect, it, vi } from 'vitest'
import { metadata } from './registration'

it('aborts a stalled metadata calculation and clears its timer', async () => {
  vi.useFakeTimers()
  try {
    let signal: AbortSignal | undefined
    const result = metadata({
      id: 'Slow',
      calculateMetadata: ({ abortSignal }) => {
        signal = abortSignal
        return new Promise(() => {})
      },
    })
    const stopped = expect(result).rejects.toThrow('too long')
    await vi.runAllTimersAsync()
    await stopped
    expect(signal?.aborted).toBe(true)
    expect(vi.getTimerCount()).toBe(0)
  } finally {
    vi.useRealTimers()
  }
})
