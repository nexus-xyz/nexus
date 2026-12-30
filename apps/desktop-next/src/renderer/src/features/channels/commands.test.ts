import { expect, it } from 'vitest'
import { choose, command, defaults, options } from './commands'

it('recognizes only stand-alone controls, including after a mention', () => {
  expect(command('@Nexus /MODEL Pro')).toEqual({ field: 'model', search: 'pro' })
  expect(command('/effort high')).toEqual({ field: 'effort', search: 'high' })
  expect(options(command('/e')!)).toEqual([{ value: 'effort', label: '/effort' }])
  for (const words of ['Use /model', '> /effort', '`/model`', '/models', '/model x\nhello', '/path/to/file']) expect(command(words)).toBeUndefined()
})

it('uses the cloud catalog and resets the previous effort on a model change', () => {
  const before = choose(defaults, 'effort', 'high')
  const choices = { model: [{ value: 'model-b', name: 'B' }], effort: [{ value: 'high', name: 'High' }] }
  expect(options(command('/model B')!, choices)).toEqual([{ value: 'model-b', label: 'B' }])
  expect(choose(before, 'model', 'model-b')).toEqual({ model: 'model-b', effort: null })
  expect(choose(before, 'effort', '')).toEqual(defaults)
})
