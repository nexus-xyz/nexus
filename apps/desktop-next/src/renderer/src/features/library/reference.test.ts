import { expect, test } from 'vitest'
import type { LibraryRow } from '@shared/rest/library'
import { referenceBlock, sourceFile } from './reference'

const row = { key: 'page:pag_1', id: 'pag_1', page: true, format: 'md', title: 'Launch: plan', version: 3, link: '' } as LibraryRow

test('a page is referenced as GPUI writes it', () => {
  expect(referenceBlock(row).split('\n')).toEqual(['Referenced Nexus artifacts:', expect.stringContaining('could not read has its link only'), '- Launch: plan · Doc · page pag_1 · v3 · -'])
  expect(referenceBlock(row, 'https://api.example')).toContain('NEXUS_GATEWAY=https://api.example nexus pages get')
  expect(sourceFile(row)).toBe('Launch- plan (pag_1).md')
})

test('a shared session is referenced by its share', () => {
  expect(referenceBlock({ ...row, key: 'art_1', id: 'art_1', page: false, format: '', link: 'https://x' })).toContain('· Chat · chat art_1 · v3 · https://x')
})
