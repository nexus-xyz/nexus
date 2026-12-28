import { describe, expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Notification } from '@shared/rest/inbox'
import { entriesOf, groupsOf, markedRows, sessionEntries, targetOf } from './items'

const item = (id: string, over: Partial<Notification> = {}): Notification => ({ id, kind: '', group: '', text: id, subject: { type: '', id: '' }, sources: [], count: 1, read: false, at: '2026-12-01T00:00:00Z', ...over })
const source = (type: string, over = {}) => ({ type, action: '', outcome: '', artifactId: '', promotionId: '', approvalId: '', appId: '', meetingId: '', ...over })

describe('inbox', () => {
  it('puts what needs the person first, then the newest, and filters by view', () => {
    const items = [item('old'), item('new', { at: '2026-12-05T00:00:00Z', read: true }), item('held', { kind: 'usage.hard_stop_reached', at: '2026-11-01T00:00:00Z' })]
    expect(entriesOf(items, 'all').map((e) => e.id)).toEqual(['held', 'new', 'old'])
    expect(entriesOf(items, 'needs').map((e) => e.id)).toEqual(['held'])
    expect(entriesOf(items, 'unread').map((e) => e.id)).toEqual(['held', 'old'])
  })

  it('puts sessions under Agents, requests under Requests, and the rest under System', () => {
    const items = [item('asked', { group: 'requests_and_approvals' }), item('approve', { group: 'requests_and_approvals', sources: [source('approval', { approvalId: 'a' })] }), item('bill', { kind: 'billing.payment_failed', group: 'usage_and_billing' }), item('joined', { kind: 'requests.member_joined', group: 'requests_and_approvals' })]
    const done = { ...entriesOf([item('done')], 'all')[0]!, kind: 'finished' as const }
    const ids = (view: 'needs' | 'agents' | 'system') => entriesOf(items, view, [done]).map((e) => e.id).sort()
    expect(ids('needs')).toEqual(['asked', 'bill'])
    expect(ids('agents')).toEqual(['approve', 'done'])
    expect(ids('system')).toEqual(['bill', 'joined'])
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
    expect(to('app_hosting', { appId: 'app_1' })).toEqual({ web: '/apps?app=app_1' })
    expect(to('meeting', { meetingId: 'mtg_1' })).toEqual({ web: '/meetings/mtg_1' })
    expect(to('limit_change')).toEqual({ settings: 'usage-limits' })
    expect(to('usage_month')).toEqual({ settings: 'usage' })
    expect(to('connector_request', {}, 'requests.connector_requested')).toEqual({ settings: 'connector-rules', row: 'requests' })
    expect(to('connector_request', {}, 'requests.connector_request_decided')).toEqual({ settings: 'connections' })
    expect(to('security_change', { action: 'org.recovery_key_changed' })).toEqual({ web: '/settings/general' })
  })

  it('opens nothing for a refused access request', () => {
    expect(targetOf(item('a', { sources: [source('artifact_access_answer', { outcome: 'denied', artifactId: 'art_1' })] }))).toBeUndefined()
  })

  const now = Date.parse('2026-12-10T00:00:00Z')
  const session = (id: string, over: Partial<SessionRow> = {}): SessionRow => ({ id, kind: 'code', title: id, state: 'idle', busy: false, openPrompts: 0, queued: 0, where: { kind: 'local' }, archived: false, createdAt: '2026-12-01T00:00:00Z', updatedAt: '2026-12-09T00:00:00Z', ...over }) as SessionRow
  const rows = [session('asks', { openPrompts: 1 }), session('broke', { state: 'failed' }), session('done'), session('old', { updatedAt: '2026-12-02T00:00:00Z' }), session('fresh', { createdAt: '2026-12-09T00:00:00Z' }), session('talk', { kind: 'chat', openPrompts: 1 }), session('busy', { busy: true })]
  const marks = { baseline: 0, items: {} }

  it('lists the sessions that failed or finished this week; one that waits is under Needs input in Work', () => {
    const entries = sessionEntries(rows, new Map(), marks, now)
    expect(entries.map((e) => [e.target, e.kind, e.needsYou])).toEqual([
      [{ session: 'broke' }, 'error', false],
      [{ session: 'done' }, 'finished', false],
    ])
  })

  it('drops a session that is marked done', () => {
    const ids = sessionEntries(rows, new Map(), marks, now).map((e) => e.id)
    expect(sessionEntries(rows, new Map(), markedRows(marks, ids, 'done', now), now)).toEqual([])
  })

  it('shows a day of account changes, and a repeat in a row, as one row each', () => {
    const change = (id: string, at: string) => item(id, { at, sources: [source('security_change', { action: 'key.created' })] })
    const stop = (id: string, at: string) => item(id, { at, text: 'A spending limit stopped a call', group: 'usage_and_billing' })
    const items = [change('a', '2026-12-05T10:00:00Z'), stop('s1', '2026-12-05T09:00:00Z'), stop('s2', '2026-12-05T08:00:00Z'), change('b', '2026-12-05T07:00:00Z'), change('c', '2026-12-04T07:00:00Z')]
    expect(groupsOf(entriesOf(items, 'all')).map((g) => [g.title, g.items.length])).toEqual([
      ['2 account changes', 2],
      ['A spending limit stopped 2 calls', 2],
      ['An API key was created', 1],
    ])
  })
})
