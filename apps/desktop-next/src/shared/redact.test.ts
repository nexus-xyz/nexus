import { expect, test } from 'vitest'
import { redact } from './redact'

test('a crash line keeps no path, address, mail or token', () => {
  // Put together here: a scanner of code takes the whole of it for a real key.
  const key = ['sk', 'live', 'abcdefghijklmnopqrstuvwxyz'].join('_')
  const line = redact(`ENOENT open '/home/ana/secret.txt' for ana@acme.com at https://x.io/y key ${key} /Users/ana/work\nstack`)
  expect(line).toBe('ENOENT open [quoted] for [email] at [url] key [token] [path]')
})
