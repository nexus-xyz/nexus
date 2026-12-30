import { describe, expect, it } from 'vitest'
import type { LibraryData, LibraryRow } from '@shared/rest/library'
import { agoOf, drawsItself, everyRow, filtered, foundAt, kindName, makersOf, PLAIN, rowsIn, search, tabOf, whenOf } from './items'

const row = (key: string, over: Partial<LibraryRow> = {}): LibraryRow => ({ key, id: key, own: false, page: true, pageId: '', title: key, format: 'html', version: 1, by: 'You', mine: true, outside: false, revoked: false, audience: '', reach: 'you', link: '', viewerUrl: '', updatedAt: '2026-12-01T00:00:00Z', ...over })
const by = { mine: false, by: 'Ana Lima' }
const data: LibraryData = {
  withMe: {
    rows: [
      row('chat', { ...by, page: false, format: '', reach: 'some', updatedAt: '2026-12-02T00:00:00Z' }),
      row('plan', { ...by, pageId: 'pag_2', format: 'md', reach: 'org', updatedAt: '2026-12-08T00:00:00Z' }),
      row('theirs', { ...by, by: 'Kim · Northwind', pageId: 'pag_3', outside: true, reach: 'link', updatedAt: '2026-11-08T00:00:00Z' }),
    ],
    next: '',
  },
  byMe: {
    rows: [
      row('share', { pageId: 'pag_1', reach: 'link', audience: 'Anyone with the link', link: '/a/1', updatedAt: '2026-12-09T00:00:00Z' }),
      row('narrow', { pageId: 'pag_1', reach: 'some', audience: 'Ana', updatedAt: '2026-12-10T00:00:00Z' }),
      row('off', { page: false, format: '', revoked: true, reach: 'link', updatedAt: '2026-10-09T00:00:00Z' }),
    ],
    next: '',
  },
  pages: { rows: [row('page:pag_1', { id: 'pag_1', own: true, pageId: 'pag_1' }), row('page:pag_4', { id: 'pag_4', own: true, pageId: 'pag_4', updatedAt: '2026-12-05T00:00:00Z' })], next: '' },
}
const all = everyRow(data)
const keys = (rows: readonly LibraryRow[]) => rows.map((r) => r.key)
const opened = { pag_2: { at: Date.parse('2026-12-20') }, pag_4: { at: Date.parse('2026-12-04') } }

describe('artifacts', () => {
  it('lists a page once, as your own, with the widest of its shares', () => {
    expect(keys(all)).toEqual(['plan', 'page:pag_4', 'chat', 'page:pag_1', 'theirs', 'off'])
    expect(all.find((r) => r.key === 'page:pag_1')).toMatchObject({ own: true, reach: 'link', link: '/a/1' })
  })

  it('opens what an address names, and your own page for a share of it', () => {
    expect(foundAt(data, 'plan')?.key).toBe('plan')
    expect(foundAt(data, 'pag_4')?.key).toBe('page:pag_4')
    expect(foundAt(data, 'share')?.key).toBe('page:pag_1')
    expect(foundAt(data, 'off')?.key).toBe('off')
    expect(foundAt(data, 'art_nobody')).toBeUndefined()
  })

  it('starts with what you opened and what you made, and nothing of the others', () => {
    expect(keys(rowsIn(all, 'recent', {}))).toEqual(['page:pag_4', 'page:pag_1'])
    expect(keys(rowsIn(all, 'recent', opened))).toEqual(['plan', 'page:pag_4', 'page:pag_1'])
    // A search there goes through everything.
    expect(keys(search(rowsIn(all, 'recent', opened, true), 'lima'))).toEqual(['plan', 'chat'])
  })

  it('keeps what was given to you apart from what everyone has', () => {
    expect(keys(rowsIn(all, 'yours', {}))).toEqual(['page:pag_4', 'page:pag_1', 'off'])
    expect(keys(rowsIn(all, 'shared', {}))).toEqual(['chat', 'theirs'])
    expect(keys(rowsIn(all, 'org', {}))).toEqual(['plan', 'page:pag_1'])
  })

  it('filters by type, person and visibility, and sorts', () => {
    expect(keys(filtered(all, { ...PLAIN, kind: 'chat', query: 'lima' }))).toEqual(['chat'])
    expect(keys(filtered(all, { ...PLAIN, by: 'Ana Lima' }))).toEqual(['plan', 'chat'])
    expect(keys(filtered(rowsIn(all, 'yours', {}), { ...PLAIN, access: 'shared' }))).toEqual(['page:pag_1'])
    expect(keys(filtered(rowsIn(all, 'yours', {}), { ...PLAIN, access: 'stopped' }))).toEqual(['off'])
    expect(keys(filtered(all, { ...PLAIN, sort: 'name' }))[0]).toBe('chat')
    expect(keys(filtered(all, { ...PLAIN, sort: 'old' }))[0]).toBe('off')
    expect(makersOf(all)).toEqual(['You', 'Ana Lima', 'Kim · Northwind'])
  })

  it('says "opened" only of what was opened here', () => {
    const now = Date.parse('2026-12-20T03:00:00Z')
    const plan = all.find((r) => r.key === 'plan')!
    expect(whenOf(plan, 'recent', opened, now)).toBe('Opened 3h ago')
    expect(whenOf(plan, 'org', opened, now)).toMatch(/^Shared Dec [78]$/)
    expect(whenOf(all.find((r) => r.key === 'page:pag_1')!, 'recent', opened, now)).toMatch(/^Edited (Nov 30|Dec 1)$/)
    expect(agoOf(Date.parse('2025-06-15T12:00:00Z'), now)).toBe('Jun 15, 2025')
    expect(agoOf(now, now)).toBe('just now')
  })

  it('knows the addresses of before, and names a page only by what it said it is', () => {
    expect([undefined, 'all', 'drafts', 'by', 'with', 'org', 'nonsense'].map(tabOf)).toEqual(['recent', 'recent', 'yours', 'yours', 'shared', 'org', 'recent'])
    expect([kindName(row('a')), kindName(row('a'), 'slides'), kindName(row('a', { format: 'board' }), 'design')]).toEqual(['Page', 'Slides', 'Whiteboard'])
  })
})

it('a card runs a page of the own organization, and never one from outside or behind a link that is off', () => {
  const page = { pageId: 'pag_1' }
  expect(drawsItself(row('mine', page))).toBe(true)
  expect(drawsItself(row('theirs', { ...page, ...by }))).toBe(true)
  expect(drawsItself(row('mine, given to people outside', { ...page, outside: true }))).toBe(true)
  expect(drawsItself(row('from outside', { ...page, ...by, outside: true }))).toBe(false)
  expect(drawsItself(row('off', { ...page, revoked: true }))).toBe(false)
  expect(drawsItself(row('a sheet', { ...page, format: 'sheet' }))).toBe(false)
})
