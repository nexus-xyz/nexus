import { expect, test } from 'vitest'
import { isShortcut } from '@shared/shortcut'
import { keysOfGlobal } from '@/models/keys'
import { globalKeys } from './globalKeys'

const press = (code: string, held: string) => ({ code, ctrlKey: held.includes('c'), metaKey: held.includes('m'), altKey: held.includes('a'), shiftKey: held.includes('s') })

test('a key press becomes keys that main takes', () => {
  const keys = [globalKeys(press('Space', 'a'), false), globalKeys(press('KeyJ', 'cs'), false), globalKeys(press('KeyJ', 'mc'), true), globalKeys(press('Backslash', 'ma'), false)]
  expect(keys).toEqual(['Alt+Space', 'CommandOrControl+Shift+J', 'CommandOrControl+Control+J', 'Super+Alt+\\'])
  expect(keys.every(isShortcut)).toBe(true)
})
test('typing is not a shortcut', () => {
  expect([globalKeys(press('KeyJ', ''), false), globalKeys(press('KeyJ', 's'), false), globalKeys(press('Escape', 'c'), false)]).toEqual([null, null, null])
})
test('it reads as the app writes keys', () => {
  expect(keysOfGlobal('CommandOrControl+Shift+J')).toBe('Mod+Shift+J')
})
