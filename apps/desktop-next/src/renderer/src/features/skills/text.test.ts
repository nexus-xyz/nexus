import { describe, expect, it } from 'vitest'
import { installs, sections } from './explore'
import { allows, diff, reads, type Viewer } from './promotions'
import { visible } from '@/lib/visible'
import { decode, edited, invalid } from './text'
import type { Card, Promotion } from '@shared/rest/catalog'

describe('a SKILL.md', () => {
  it('is refused when blank, unchanged or too big', () => {
    expect(invalid(' ', 'x')).toBe('Write the SKILL.md first.')
    expect(invalid('x', 'x')).toBe('Change the text first.')
    expect(invalid('é'.repeat(600_000), '')).toBe('A SKILL.md is at most 1 MiB of UTF-8 text.')
    expect(invalid('y', 'x')).toBe('')
  })
  it('keeps its line endings and byte-order mark, and refuses a mix', () => {
    expect(edited('a\nc', '\uFEFFa\r\nb')).toEqual({ text: '\uFEFFa\r\nc' })
    expect(edited('a', 'a\r\nb\n')).toHaveProperty('error')
    expect(decode(new Uint8Array([0xef, 0xbb, 0xbf, 97]))).toEqual({ text: '\uFEFFa' })
    expect(decode(new Uint8Array([0xff]))).toHaveProperty('error')
  })
  it('writes hidden characters out', () => expect(visible('a \u202Eb\r\n\u00a0')).toBe('a [U+202E]b\r\n[U+00A0]'))
})

const p = { state: 'held', scope: 'team', teamId: 't2', requestedBy: 'u_ana' } as Promotion
const viewer = (perms: string[], lead = false): Viewer => ({ userId: 'u_me', personal: false, can: (x) => perms.includes(x), teams: [{ id: 't1', parentId: '', lead }, { id: 't2', parentId: 't1', lead: false }] })

describe('a promotion request', () => {
  it('is decided by an approver, or a lead above its team, never its author', () => {
    expect(allows(p, 'approve', viewer(['skills.promote', 'skills.approve_org']))).toBe(true)
    expect(allows(p, 'approve', viewer(['skills.promote', 'skills.approve_team'], true))).toBe(true)
    expect(allows(p, 'approve', viewer(['skills.promote', 'skills.approve_team']))).toBe(false)
    expect(allows({ ...p, requestedBy: 'u_me' }, 'approve', viewer(['skills.promote', 'skills.approve_org']))).toBe(false)
    expect(allows({ ...p, requestedBy: 'u_me' }, 'withdraw', viewer(['skills.promote']))).toBe(true)
    expect(allows(p, 'withdrawAll', viewer(['skills.promote', 'skills.approve_org']))).toBe(false)
  })
  it('shows the changed middle', () => expect(diff('a\nb\nc\n', 'a\nx\nc\n')).toContain('@@ -2,1 +2,1 @@\n-b\n+x\n'))
  it('reads look-alike names as one', () => expect(reads('Code-Review_1')).toBe(reads('codereview l')))
})

const card = (slug: string) => ({ handle: 'a', slug }) as Card
describe('the catalog', () => {
  it('shows one list while it is small, and each item once', () => {
    expect(sections([card('x')], [card('x'), card('y')], [card('y'), card('z')]).map((s) => [s.title, s.cards.map((c) => c.slug)])).toEqual([
      ['Staff picks', ['x']],
      ['Everything', ['y', 'z']],
    ])
    const many = Array.from({ length: 20 }, (_, i) => card(`c${i}`))
    expect(sections([], many, many).map((s) => [s.title, s.cards.length])).toEqual([['Most installed', 6], ['New and updated', 6]])
  })
  it('counts installs briefly', () => expect([1, 48, 1240, 3_000_000].map(installs)).toEqual(['1 install', '48 installs', '1.2k installs', '3M installs']))
})
