import { describe, expect, it } from 'vitest'
import type { Notification } from '@shared/rest/inbox'
import { entriesOf, groupsOf, targetOf, viewOf } from './items'
import { noticesOf } from './team'

const item = (id: string, over: Partial<Notification> = {}): Notification => ({ id, kind: '', group: '', text: id, subject: { type: '', id: '' }, sources: [], count: 1, read: false, at: '2026-12-01T00:00:00Z', ...over })
const source = (type: string, over = {}) => ({ type, action: '', outcome: '', artifactId: '', promotionId: '', approvalId: '', appId: '', meetingId: '', ...over })

describe('inbox', () => {
  it('lists the news, the newest first, without what has a card of its own', () => {
    const items = [item('old'), item('new', { at: '2026-12-05T00:00:00Z', read: true }), item('held', { kind: 'usage.hard_stop_reached', at: '2026-12-05T00:00:00Z' }), item('past', { kind: 'usage.hard_stop_reached', at: '2026-11-01T00:00:00Z' }), item('bill', { kind: 'billing.payment_failed' })]
    expect(entriesOf(items, Date.parse('2026-12-06T00:00:00Z')).map((e) => e.id)).toEqual(['new', 'old', 'past'])
  })

  it('makes one card of the same trouble again and again, and one of each request', () => {
    const items = [item('s1', { kind: 'usage.hard_stop_reached' }), item('s2', { kind: 'usage.hard_stop_reached' }), item('a1', { kind: 'requests.approval_waiting' }), item('a2', { kind: 'requests.approval_waiting' }), item('who', { kind: 'requests.artifact_access_requested' })]
    expect(noticesOf(items).map(({ notes }) => notes)).toEqual([['s1', 's2'], ['a1'], ['a2']])
  })

  it('counts the calls in a spending alert and keeps every notification for Done', () => {
    const stop = (id: string, count: number) => item(id, { kind: 'usage.hard_stop_reached', text: 'A spending limit stopped a call', count })
    expect(noticesOf([stop('a', 1)])).toMatchObject([{ title: 'A spending limit stopped a call' }])
    expect(noticesOf([stop('a', 2), stop('b', 3)])).toMatchObject([{ notes: ['a', 'b'], title: 'A spending limit stopped 5 calls' }])
  })

  it('takes the views of earlier links', () => {
    expect(['all', 'needs', 'agents', undefined, 'system', 'unread', 'done'].map(viewOf)).toEqual(['you', 'you', 'you', 'you', 'updates', 'updates', 'done'])
  })

  it('leads a security change to the settings it touched', () => {
    expect(targetOf(item('a', { sources: [source('security_change', { action: 'key.created' })] }))).toEqual({ settings: 'api-keys' })
    expect(targetOf(item('b', { sources: [source('security_change', { action: 'auth.device_approved' })] }))).toEqual({ settings: 'audit' })
  })

  it('keeps the organization out of the viewer and approval pages, and in the others', () => {
    expect(targetOf(item('a', { sources: [source('artifact_access_answer', { outcome: 'granted', artifactId: 'art_1' })] }))).toEqual({ site: '/a/art_1' })
    expect(targetOf(item('b', { sources: [source('approval', { approvalId: 'apr_1' })] }))).toEqual({ site: '/app/approvals/apr_1' })
    expect(targetOf(item('c', { sources: [source('referral')] }))).toEqual({ settings: 'referrals' })
  })

  it('opens a request for a skill in the app: one by itself, several in their list', () => {
    const sources = [source('skill_promotion', { promotionId: 'spr_1' })]
    expect(targetOf(item('a', { kind: 'requests.skill_promotion_requested', sources }))).toEqual({ settings: 'skill-requests', row: 'request:spr_1' })
    expect(targetOf(item('b', { kind: 'requests.skill_promotion_requested', count: 2, sources }))).toEqual({ settings: 'skill-requests', row: undefined })
    expect(targetOf(item('c', { kind: 'requests.skill_promotion_approved', count: 2, sources }))).toEqual({ settings: 'skill-requests', row: 'mine' })
  })

  it('leads each other notice somewhere', () => {
    const to = (type: string, over = {}, kind = '') => targetOf(item('a', { kind, sources: [source(type, over)] }))
    expect(to('app_hosting', { appId: 'app_1' })).toEqual({ settings: 'apps', row: 'app_1' })
    expect(to('meeting', { meetingId: 'mtg_1' })).toEqual({ meeting: 'mtg_1' })
    expect(to('artifact_report', { artifactId: 'art_7' }, 'requests.artifact_reported')).toEqual({ settings: 'external-shares', row: 'art_7' })
    expect(to('limit_change')).toEqual({ settings: 'usage-limits' })
    expect(to('usage_month')).toEqual({ settings: 'usage' })
    expect(to('connector_request', {}, 'requests.connector_requested')).toEqual({ settings: 'connector-rules', row: 'requests' })
    expect(to('connector_request', {}, 'requests.connector_request_decided')).toEqual({ settings: 'connections' })
    expect(to('security_change', { action: 'org.recovery_key_changed' })).toEqual({ settings: 'general' })
  })

  it('opens nothing for a refused access request', () => {
    expect(targetOf(item('a', { sources: [source('artifact_access_answer', { outcome: 'denied', artifactId: 'art_1' })] }))).toBeUndefined()
  })

  it('shows a day of account changes, and a repeat in a row, as one row each', () => {
    const change = (id: string, at: string) => item(id, { at, sources: [source('security_change', { action: 'key.created' })] })
    const stop = (id: string, at: string) => item(id, { at, text: 'A spending limit stopped a call', group: 'usage_and_billing' })
    const items = [change('a', '2026-12-05T10:00:00Z'), stop('s1', '2026-12-05T09:00:00Z'), stop('s2', '2026-12-05T08:00:00Z'), change('b', '2026-12-05T07:00:00Z'), change('c', '2026-12-04T07:00:00Z')]
    expect(groupsOf(entriesOf(items, 0)).map((g) => [g.title, g.items.length])).toEqual([
      ['2 account changes', 2],
      ['A spending limit stopped 2 calls', 2],
      ['An API key was created', 1],
    ])
  })
})
