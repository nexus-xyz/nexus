import type { SpeechNews } from '@shared/speech'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { type Heard, listen } from './ears'

const lines: { tell(news: SpeechNews): void; closed: boolean }[] = []
const stop = vi.fn()
vi.mock('@/services/platform', () => ({
  platform: () => ({
    speech: async (tell: (news: SpeechNews) => void) => {
      const line = { tell, closed: false }
      lines.push(line)
      return { send() {}, finish() {}, close: () => void (line.closed = true) }
    },
  }),
}))
vi.mock('@/services/microphone', () => ({ openMicrophone: async () => ({ name: 'Mic', fellBack: false, stop }), problemOf: () => 'failed', microphones: vi.fn(), onMicrophones: vi.fn() }))
vi.mock('./microphone', () => ({ useMicrophone: { getState: () => ({}) } }))

beforeEach(() => void vi.useFakeTimers())
afterEach(() => (vi.useRealTimers(), (lines.length = 0), stop.mockClear()))
const settle = () => vi.advanceTimersByTimeAsync(0)
async function call() {
  const heard: Heard[] = []
  const taken = vi.fn()
  const ears = listen({ lasting: true, tell: (one) => heard.push(one), taken })
  await settle()
  return { heard, taken, ears }
}
const opens = () => lines.at(-1)!.tell({ kind: 'open' })
const breaks = async (heard = false, over = false) => (lines.at(-1)!.tell({ kind: 'closed', over, heard, problem: 'failed' }), await settle())

// Gateway limits how many lines it opens: a line that keeps breaking must not ask for one after the other.
test.each([false, true])('a line that keeps ending with nothing heard is given up after three (ended by the service: %s)', async (over) => {
  const { heard } = await call()
  for (let at = 0; at < 3; at++) {
    opens()
    await breaks(false, over)
  }
  expect(lines).toHaveLength(3)
  expect(heard.at(-1)).toEqual({ kind: 'ended', problem: 'failed', lost: true })
  expect(stop).toHaveBeenCalledOnce()
})

test('one that brought words, or was there for a while, does not count as broken', async () => {
  const { heard } = await call()
  for (let at = 0; at < 4; at++) {
    opens()
    await breaks(true)
  }
  for (let at = 0; at < 4; at++) {
    opens()
    await vi.advanceTimersByTimeAsync(20_000)
    await breaks()
  }
  expect(lines).toHaveLength(9)
  expect(heard.some(({ kind }) => kind === 'ended')).toBe(false)
})

test('the microphone has one listener: the next one ends the one before', async () => {
  const first = await call()
  opens()
  const second = await call()
  expect(first.taken).toHaveBeenCalledOnce()
  expect(lines[0]!.closed).toBe(true)
  expect(second.taken).not.toHaveBeenCalled()
  second.ears.close()
})
