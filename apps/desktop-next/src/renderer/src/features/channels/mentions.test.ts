import { expect, it } from 'vitest'
import { editable, shifted, stored } from './mentions'

it('round trips selected accounts with the same handle and an emoji before them', () => {
  const original = '👋 @[nexus:user:one] and @[nexus:user:two]'
  const { words, mentions } = editable(original, () => 'sam')
  expect(words).toBe('👋 @sam and @sam')
  expect(stored(words, mentions)).toBe(original)
  const next = 'Hi ' + words
  expect(stored(next, shifted(words, next, mentions))).toBe('Hi ' + original)
  const edited = words.replace('and @sam', 'and @alex')
  expect(stored(edited, shifted(words, edited, mentions))).toBe('👋 @[nexus:user:one] and @alex')
})

it('never guesses an actor from a typed name and skips code, addresses and quotes', () => {
  for (const text of ['> @sam', '`@sam`', 'here@sam', '@samuel'])
    expect(stored(text, [{ at: text.indexOf('@'), name: '@sam', actor: 'nexus:user:one' }])).toBe(text)
  expect(stored('Hi @sam', [])).toBe('Hi @sam')
})
