import { expect, it, test } from 'vitest'
import { asksNexus, channelName } from './text'

test('only an explicit mention in prose asks Nexus', () => {
  for (const text of ['@nexus fix it', 'Please, @Nexus: help', 'Thanks (@nexus).']) expect(asksNexus(text), text).toBe(true)
  for (const text of ['`@nexus` help', '> @nexus said', '```\n@nexus\n```', 'mail me@nexus.example', '@nexus.xyz', '@nexuses']) expect(asksNexus(text), text).toBe(false)
})

it('makes a channel address of what was typed, and none that the Board refuses', () => {
  expect(channelName(' #Design Reviews ')).toBe('design-reviews')
  expect(channelName('team/é')).toBeUndefined()
  expect(channelName('dm/abc')).toBeUndefined()
  expect(channelName('-x')).toBeUndefined()
})
