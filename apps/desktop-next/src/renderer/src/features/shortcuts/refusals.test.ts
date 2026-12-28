import { expect, test } from 'vitest'
import { setPlatform } from '@/services/platform'
import { keysOf, normalKeys } from '@/models/keys'
import { refusal } from './refusals'

test('the keys the system, text boxes and the app keep are refused', () => {
  setPlatform({ os: 'linux' } as never)
  expect(refusal('Mod+W')).toBe('Your system uses this shortcut.')
  expect(refusal('Ctrl+`')).toBe('Your system uses this shortcut.')
  expect(refusal('Mod+Shift+Z')).toBe('Text boxes use this shortcut.')
  expect(refusal('Mod+Shift+C')).toBeUndefined()
})

test('the number keys of the side pane are Control on a Mac and Control with Alt elsewhere', () => {
  expect(normalKeys('Panel+1', true)).toBe('Ctrl+1')
  expect(normalKeys('Panel+1', false)).toBe('Mod+Alt+1')
})

test('a sign typed with Alt or Shift goes by its place on the keyboard', () => {
  const press = { metaKey: false, ctrlKey: false, altKey: false, shiftKey: false }
  expect(keysOf({ ...press, key: '÷', code: 'Slash', altKey: true }, true)).toBe('Alt+/')
  expect(keysOf({ ...press, key: '{', code: 'BracketLeft', metaKey: true, shiftKey: true }, true)).toBe('Mod+Shift+[')
  expect(keysOf({ ...press, key: '~', code: 'Backquote', ctrlKey: true, shiftKey: true }, false)).toBe('Mod+Shift+~')
})
