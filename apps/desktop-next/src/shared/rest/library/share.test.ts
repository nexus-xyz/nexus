import { expect, test } from 'vitest'
import type { Rest } from '../api'
import { GatewayError } from '../../gateway'
import library from './calls'

const answering = (get: () => unknown) => ({ get: async () => get() }) as unknown as Rest
const read = (get: () => unknown) => library['library.share']!({ id: 'art_1' }, answering(get))

test('a share is read by its own id', async () => {
  const row = await read(() => ({ id: 'art_1', kind: 'page', pageId: 'pag_1', pageFormat: 'md', title: 'Plan', author: { name: 'Ana' }, audience: { kind: 'external' }, variant: 'member', mine: false }))
  expect(row).toMatchObject({ key: 'art_1', page: true, pageId: 'pag_1', by: 'Ana', outside: false })
  expect(await read(() => ({ id: 'art_1', variant: 'external' }))).toMatchObject({ outside: true })
})

test('one that is gone or not for this person is none, and a fault stays a fault', async () => {
  const refused = (status: number) => read(() => { throw new GatewayError('No.', status, 'x', null) })
  expect(await refused(404)).toBeNull()
  expect(await refused(403)).toBeNull()
  await expect(refused(503)).rejects.toThrow('No.')
})
