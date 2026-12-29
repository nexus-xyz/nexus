import { expect, it } from 'vitest'
import { xxh64 } from './xxh64'

it('matches the empty and abc XXH64 vectors', () => {
  expect(xxh64(new Uint8Array(), 0)).toBe('ef46db3751d8e999')
  expect(xxh64(new TextEncoder().encode('abc'), 0)).toBe('44bc2cf5ad770999')
})

it('hashes the byte after a full 32-byte stripe', () => {
  expect(xxh64(Uint8Array.from({ length: 33 }, (_, i) => i), 0)).toBe('0c535d1acafb8ead')
})
