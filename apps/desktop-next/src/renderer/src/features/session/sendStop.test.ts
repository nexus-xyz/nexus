import { expect, test } from 'vitest'
import { type Link, whenConnected } from './sendStop'

function link(first: string) {
  let kind = first
  const listeners = new Set<(s: { kind: string }) => void>()
  return {
    status: () => ({ kind }),
    statusChanges(listener: (s: { kind: string }) => void) {
      listeners.add(listener)
      return () => void listeners.delete(listener)
    },
    become(next: string) {
      kind = next
      for (const listener of listeners) listener({ kind })
    },
    listeners,
  } satisfies Link & { become(next: string): void; listeners: Set<unknown> }
}

test('a held message goes once, when the service connects', async () => {
  const service = link('connecting')
  let went = 0
  void whenConnected(service, new AbortController().signal).then((up) => up && went++)
  service.become('waiting')
  service.become('up')
  service.become('up')
  await Promise.resolve()
  expect(went).toBe(1)
  expect(service.listeners.size).toBe(0)
})

test('leaving first drops the wait', async () => {
  const service = link('connecting')
  const leave = new AbortController()
  const waited = whenConnected(service, leave.signal)
  leave.abort()
  expect(await waited).toBe(false)
  expect(await whenConnected(link('up'), leave.signal)).toBe(true)
})
