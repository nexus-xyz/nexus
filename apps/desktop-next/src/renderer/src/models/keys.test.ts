import { expect, test } from 'vitest'
import { setPlatform } from '@/services/platform'
import { keysLabel, keysOf, normalKeys } from './keys'

const press = { key: '`', code: 'Backquote', metaKey: false, ctrlKey: true, altKey: false, shiftKey: false }

test('a Control shortcut is the Control key on every computer', () => {
  for (const [os, label] of [['mac', '⌃`'], ['linux', 'Ctrl `']] as const) {
    setPlatform({ os } as never)
    expect(keysOf(press)).toBe(normalKeys('Ctrl+`'))
    expect(keysLabel('Ctrl+`')).toBe(label)
  }
})

test('no hint names a key that a Mac does not have', () => {
  const files = import.meta.glob<string>(['../features/**/*.tsx', '!../features/gallery/**'], { query: '?raw', import: 'default', eager: true })
  const fixed = Object.entries(files).flatMap(([name, text]) => (/(["'`>][^"'`<\n]*\bCtrl[ +,][^\n]*)/.test(text.replace(/\/\/.*$/gm, '').replace(/(keysLabel|keyCaps)\([^)]*\)/g, '')) ? [name] : []))
  expect(fixed).toEqual([])
})

test('a shortcut on the plus key names it', () => {
  expect(keysLabel('Mod++')).toMatch(/\+$/)
  expect(keysLabel('Mod+-')).toMatch(/-$/)
})
