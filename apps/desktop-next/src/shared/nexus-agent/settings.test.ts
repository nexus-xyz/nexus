import { afterEach, describe, expect, it, vi } from 'vitest'
import { Gateway } from '../gateway'
import { approvalsOf, briefOf, handlers, introOf, memoryOf, privacyOf, watchOf } from './settings'

const approvals = { tiers: 'on', spendLimitUsd: '50.00', ownLine: false, defaultSpendLimitUsd: '50.00', maxSpendLimitUsd: '200.00', rules: [{ id: 'allow_1', kind: 'send', to: 'ana@acme.test', since: '2026-12-01T10:00:00Z' }] }
afterEach(() => vi.unstubAllGlobals())
const answers = (status: number, body: unknown) => {
  const fetch = vi.fn(async (..._args: unknown[]) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } }))
  vi.stubGlobal('fetch', fetch)
  return fetch
}
const rest = new Gateway({ base: 'http://127.0.0.1:1', token: 'secret', client: 'test' } as never)

describe('what it may do alone is read whole or not at all', () => {
  it('takes no amount or rule that it is not sure of', () => {
    expect(approvalsOf(approvals).rules).toHaveLength(1)
    for (const wrong of [{ spendLimitUsd: '50' }, { spendLimitUsd: '-1.00' }, { rules: undefined }, { rules: [{ id: 'x' }] }, { tiers: 'maybe' }, { ownLine: undefined }]) expect(() => approvalsOf({ ...approvals, ...wrong }), JSON.stringify(wrong)).toThrow()
  })
  it('offers “Sent using Nexus” only where the service has the choice', () => {
    expect(approvalsOf(approvals)).not.toHaveProperty('signs')
    expect(approvalsOf({ ...approvals, signMessages: false }).signs).toBe(false)
    expect(approvalsOf({ ...approvals, signMessages: 'yes' })).not.toHaveProperty('signs')
  })
  it('starts from replies when the organization sets no limit, or one that says never', () => {
    expect(approvalsOf(approvals).trustCap).toBe('replies')
    expect(approvalsOf({ ...approvals, trustCap: 'never' }).trustCap).toBe('replies')
    expect(approvalsOf({ ...approvals, trustCap: 'ask_first' }).trustCap).toBe('ask_first')
  })
  it('shows no page of accounts that leaves one out', () => {
    const pause = { paused: false }
    expect(() => privacyOf({ pause, links: [], accounts: [{ connector: 'gmail' }] })).toThrow()
    expect(privacyOf({ pause, links: [], accounts: [] }).pause.paused).toBe(false)
  })
})

it('leaves out a note that does not read, and says whether it can be changed', () => {
  const view = memoryOf({ notes: [{ id: 'n', text: 'Tea', createdAt: '2026-12-01T10:00:00Z', audience: 'dm' }, { id: 'm' }] })
  expect(view.notes.map(({ id }) => id)).toEqual(['n'])
  expect([view.controls, view.paused]).toEqual([false, undefined])
})

it('takes no link of a watch that is not one', () => {
  const watch = { id: 'w1', target: { kind: 'pull', repo: 'a/b', number: 1 }, every: false, cadence: 'often', until: '2026-12-30T10:00:00Z', tells: ['push'], paused: false, since: '2026-12-20T10:00:00Z', said: 'x', link: 'https://github.com/a/b/pull/1', lastFired: null }
  expect(watchOf(watch)?.id).toBe('w1')
  expect(watchOf({ ...watch, link: 'javascript:alert(1)' })).toBeUndefined()
  expect(watchOf({ ...watch, target: { kind: 'pull', repo: '../b c', number: 1 } })).toBeUndefined()
})

it('reads which sessions the person took over, and takes one over or back', async () => {
  const fetch = answers(200, { children: [{ id: 'cs_1', takenOverAt: '2026-12-24T10:00:00.123Z' }, { id: 'cs_2', takenOverAt: null }, { title: 'none' }] })
  expect(await handlers['nexus.children']!({ session: 'c 1' }, rest)).toEqual([{ id: 'cs_1', taken: true }, { id: 'cs_2', taken: false }])
  await handlers['nexus.takeOver']!({ id: 'cs_2' }, rest)
  await handlers['nexus.takeOver']!({ id: 'cs_1', back: true }, rest)
  expect(fetch.mock.calls.map(([url]) => new URL(String(url)).pathname)).toEqual(['/v1/agents/conversations/c%201/children', '/v1/sessions/cs_2/take-over', '/v1/sessions/cs_1/hand-back'])
})

it('ends an invitation with a link only while it admits somebody', async () => {
  const code = (body: object) => (answers(200, body), handlers['nexus.inviteCode']!(undefined, rest))
  expect(await code({ handle: 'sam', code: 'sam-7f2', enabled: true, invitesLeft: 2 })).toBe('sam')
  expect(await code({ handle: null, code: 'sam-7f2' })).toBe('sam-7f2')
  expect(await code({ code: 'sam-7f2', invitesLeft: 0 })).toBeNull()
  expect(await code({ code: 'sam-7f2', enabled: false })).toBeNull()
})

it('shows a brief whole or not at all', () => {
  const brief = { day: '2026-12-24', at: '2026-12-24T07:58:00.000Z', lang: 'en', head: 'Morning, Sam. Two things today:', lines: ['Design review at 14:00', 'Kim waits for the numbers'], errands: 'One errand needs you.' }
  expect(briefOf({ brief })).toEqual({ at: brief.at, head: brief.head, lines: brief.lines })
  for (const wrong of [null, { ...brief, at: 'today' }, { ...brief, lines: ['a', 7] }, { ...brief, lines: ['a', 'b', 'c', 'd'] }, { ...brief, head: ' ' }, { ...brief, head: 'x'.repeat(401) }]) expect(briefOf({ brief: wrong })).toBeNull()
})

describe('a part that the service does not offer', () => {
  it('is null for the page, and other trouble is an error with words', async () => {
    answers(503, { error: 'watches_off', detail: 'off' })
    expect(await handlers['nexus.watches']!(undefined, rest)).toBeNull()
    answers(404, { error: 'not_found' })
    expect(await handlers['nexus.model']!(undefined, rest)).toBeNull()
    answers(503, { error: 'agents_busy', detail: 'Come back later.' })
    await expect(handlers['nexus.memory']!(undefined, rest)).rejects.toThrow('Come back later.')
  })
  it('is never a change that seems done', async () => {
    answers(404, { error: 'not_found' })
    await expect(handlers['nexus.forgetNote']!({ id: 'n' }, rest)).rejects.toThrow()
  })
})

it("says how a message ended that couldn't be taken back", async () => {
  answers(409, { error: { code: 'hold_settled', message: 'Too late', details: { hold: { status: 'sent' } } } })
  expect(await handlers['nexus.undoHold']!({ id: 'h' }, rest)).toBe('sent')
})

it('greets once, with three things to ask at most', () => {
  const body = { firstOpen: true, line: ' Hello ', starters: ['a', 'a', 'b', '', 'c', 'd'], reads: ['GitHub'] }
  expect(introOf(body)).toEqual({ starters: ['a', 'b', 'c'], reads: ['GitHub'] })
  for (const no of [{ firstOpen: false }, { ...body, starters: [] }, null]) expect(introOf(no)).toBeNull()
})

it('knows a first open also without anything to ask', async () => {
  answers(200, { firstOpen: true })
  expect(await handlers['nexus.firstOpen']!(undefined, rest)).toBe(true)
  answers(200, {})
  expect(await handlers['nexus.firstOpen']!(undefined, rest)).toBe(false)
})

it('looks for work only where the service says that it can', async () => {
  answers(200, { firstOpen: false, find: true })
  expect(await handlers['nexus.finds']!(undefined, rest)).toBe(true)
  answers(200, { firstOpen: true })
  expect(await handlers['nexus.finds']!(undefined, rest)).toBe(false)
})

it('looks each morning only where the service can, for the session it was asked in', async () => {
  answers(200, { firstOpen: false, find: true })
  expect(await handlers['nexus.look']!(undefined, rest)).toBeNull()
  const routine = { id: 'r2', schedule: { at: '09:00' }, look: { conversation: 'c1' } }
  answers(200, { look: true, routines: [{ id: 'r1', schedule: { at: '08:00' } }, routine] })
  expect(await handlers['nexus.look']!(undefined, rest)).toEqual({ on: { id: 'r2', at: '09:00' } })
  answers(200, { look: true, routines: [] })
  expect(await handlers['nexus.look']!(undefined, rest)).toEqual({ on: null })
  const fetch = answers(201, { routine })
  expect(await handlers['nexus.keepLook']!({ session: 'c1', timezone: 'Europe/Lisbon' }, rest)).toEqual({ id: 'r2', at: '09:00' })
  expect(JSON.parse(String((fetch.mock.calls[0] as unknown as [string, RequestInit])[1].body))).toMatchObject({ look: { conversation: 'c1' }, schedule: { at: '09:00', days: ['mon', 'tue', 'wed', 'thu', 'fri'], timezone: 'Europe/Lisbon' } })
  // A yes that did not arrive is no yes.
  answers(503, { error: 'routines_off', detail: 'Off.' })
  await expect(handlers['nexus.keepLook']!({ session: 'c1', timezone: 'UTC' }, rest)).rejects.toThrow('Off.')
})
