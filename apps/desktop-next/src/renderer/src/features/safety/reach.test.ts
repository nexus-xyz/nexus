import { expect, it } from 'vitest'
import { downAfter } from './reach'

it('stays out of reach through every new try, until one gets through', () => {
  const seen = (['connecting', 'waiting', 'connecting', 'waiting', 'connecting', 'up', 'connecting'] as const).reduce<boolean[]>((all, kind) => [...all, downAfter(all.at(-1) ?? false, kind)], [])
  expect(seen).toEqual([false, true, true, true, true, false, false])
})
