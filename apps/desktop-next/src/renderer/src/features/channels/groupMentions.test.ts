import { expect, it } from 'vitest'
import { insertGroup } from './groupMentions'
import { stored } from './mentions'

const me = 'nexus:user:me'
const sam = { actor: 'nexus:user:sam', handle: 'sam' }
const lee = { actor: 'nexus:user:lee', handle: 'lee' }

it('expands a selection once per recipient and preserves existing selections', () => {
  const edit = insertGroup('👋 @eng @sam', 3, 7, [{ at: 8, actor: sam.actor, name: '@sam' }], [sam, lee, lee, { actor: me, handle: 'me' }], me)!
  expect(edit.text).toBe('👋 @lee  @sam')
  expect(stored(edit.text, edit.mentions)).toBe('👋 @[nexus:user:lee]  @[nexus:user:sam]')
})

it('leaves empty groups alone and rejects oversized expansions', () => {
  expect(insertGroup('@', 0, 1, [], [], me)).toBeUndefined()
  expect(() => insertGroup('@' + ' '.repeat(9999), 0, 1, [], [sam], me)).toThrow()
})
