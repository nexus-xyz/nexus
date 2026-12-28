import { Text } from '@codemirror/state'
import { expect, test } from 'vitest'
import { around, insertion, maySend } from './suggest'

const bytes = (text: string) => new TextEncoder().encode(text).length
const doc = (text: string) => Text.of(text.split('\n'))

test('nearby code: bounded in bytes, no character cut, and nothing at the start of a line', () => {
  const before = `${'🌱'.repeat(2_000)}let value = `
  const found = around(doc(before + '日'.repeat(1_000)), before.length)!
  expect(bytes(found.prefix)).toBeLessThanOrEqual(4_096)
  expect(found.prefix.endsWith('let value = ')).toBe(true)
  expect(found.prefix).not.toMatch(/^[\udc00-\udfff]/)
  expect(bytes(found.suffix)).toBeLessThanOrEqual(1_024)
  expect(found.suffix).not.toBe('')
  expect(around(doc('fn main() {\n    '), 16)).toBeUndefined()
})

test('a closing sign that is there already does not come twice, and only an answer in the agreed form counts', () => {
  const at = { prefix: 'print(', suffix: ');\n}' }
  expect(insertion('{"insert":"42)"}', at)).toBe('42')
  expect(insertion('{"insert":"42,\\r\\n  b"}', at)).toBe('42,\n  b')
  expect(insertion('{"insert":")"}', at)).toBeUndefined()
  expect(insertion('I suggest 42', at)).toBeUndefined()
  expect(insertion(JSON.stringify({ insert: 'a\n'.repeat(9) }), at)).toBeUndefined()
})

test('files that may hold a secret stay here', () => {
  for (const path of ['.env', 'config/.env.development', 'certs/PRIVATE.PEM', '.ssh/config', 'secrets/token.rs', 'credentials.json']) expect(maySend(path), path).toBe(false)
  expect(maySend('src/main.rs')).toBe(true)
})
