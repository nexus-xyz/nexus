import { expect, test } from 'vitest'
import { inTurn } from './previews'

const tick = () => new Promise((go) => setTimeout(go, 5))

test('four at a time, and one that left the screen is never read', async () => {
  let running = 0
  let most = 0
  let read = 0
  const ends: (() => void)[] = []
  const work = async () => {
    read++
    most = Math.max(most, ++running)
    await new Promise<void>((go) => ends.push(go))
    running--
  }
  const gone = new AbortController()
  const passed = new AbortController()
  const early = inTurn(passed.signal, work, 1).catch(() => 'passed')
  passed.abort()
  const all = Array.from({ length: 6 }, () => inTurn(new AbortController().signal, work, 0))
  await tick()
  const late = inTurn(gone.signal, work, 0).catch(() => 'gone')
  await tick()
  gone.abort()
  while (ends.length) {
    ends.shift()!()
    await tick()
  }
  await Promise.all(all)
  expect([await early, await late, most, read, running]).toEqual(['passed', 'gone', 4, 6, 0])
})
