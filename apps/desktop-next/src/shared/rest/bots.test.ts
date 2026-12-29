import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import bots, { type RunSteps } from './bots'
import { readBot, readProposal, readRun, readTrigger } from './bots/calls'

const no = (status: number) => new GatewayError('No.', status, null, null)
/** A Gateway that answers these paths, in turn. */
function gateway(answers: Record<string, unknown[]>) {
  const asked: [string, unknown, unknown][] = []
  const one = (verb: string) => async (path: string, body?: unknown, headers?: unknown) => {
    asked.push([`${verb} ${path}`, body, headers])
    const next = answers[`${verb} ${path}`]?.shift()
    if (next === undefined) throw new Error(`${verb} ${path} wasn't expected`)
    if (next instanceof Error) throw next
    return next
  }
  return { asked, rest: { get: one('GET'), post: one('POST'), put: one('PUT'), patch: one('PATCH'), delete: one('DELETE') } as unknown as Rest }
}

describe('what Gateway says of a bot', () => {
  it('says when a proposal holds something that this app cannot show, so that nobody says yes to it unseen', () => {
    const read = (change: object) => readProposal({ id: 'p', runId: 'r', state: 'open', change })?.change
    expect(read({ addTriggers: [{ kind: 'time', prompt: 'Go', schedule: { cron: '0 9 * * *' } }], removeTriggers: ['t'] })).toMatchObject({ more: false, remove: ['t'], add: [{ kind: 'time', schedule: { cron: '0 9 * * *', timezone: '' } }] })
    expect(read({ instructions: 'x', trust: 'trusted' })?.more).toBe(true)
    expect(read({ addTriggers: [{ kind: 'time', prompt: 'Go', allowedSenders: ['u'] }] })?.more).toBe(true)
  })
  it('leaves out what has no id, and calls a word it does not know unknown', () => {
    expect(readBot({ name: 'Triage' })).toBeNull()
    expect(readBot({ id: 'b', ownerKind: 'robot', pays: 'gold', paused: true, pausedReason: 'moon', limits: { runsPerHour: 5 } })).toMatchObject({ owner: 'unknown', pays: 'unknown', pausedReason: 'unknown', runsPerHour: 5, nexus: false })
    expect(readBot({ id: 'b', kind: 'nexus' })?.nexus).toBe(true)
  })
  it('reads a run, its sessions and why it did not start', () => {
    expect(readRun({ id: 'r', status: 'paused', queuedAt: '2026-12-21T07:00:00Z', sessions: [{ role: 'run' }, { id: 's', role: 'run', attempt: 2 }], reason: { code: 'plan_used_up', untilMs: 5 } })).toMatchObject({
      status: 'unknown',
      queuedAt: Date.parse('2026-12-21T07:00:00Z'),
      sessions: [{ id: 's', role: 'run', attempt: 2 }],
      reason: { code: 'plan_used_up', until: 5 },
    })
    expect(readRun({ id: 'r', reason: {} })?.reason).toBeUndefined()
  })
  it('keeps a filter as it is, so that a change of one thing loses nothing', () => {
    expect(readTrigger({ id: 't', kind: 'github', filter: { kind: 'push', secret: 1 }, enabled: true })).toMatchObject({ filter: { kind: 'push', secret: 1 }, enabled: true, allowedSenders: [] })
  })
})

describe('the steps of a run', () => {
  const steps = (rest: Rest) => bots['bots.steps']!({ session: 'cs 1', after: 7 }, rest) as Promise<RunSteps>
  const place = { machine: { id: 'cm' }, threadId: 'th' }
  const page = 'GET /v1/cloud/machines/cm/history/th/events?after=7&limit=500'

  it('says a machine that starts apart from one that is not this person’s', async () => {
    expect(await steps(gateway({ 'GET /v1/sessions/cs%201': [{ id: 'cs 1' }] }).rest)).toEqual({ kind: 'starting' })
    for (const status of [403, 404, 405]) expect(await steps(gateway({ 'GET /v1/sessions/cs%201': [no(status)] }).rest)).toEqual({ kind: 'closed', why: 'refused' })
    await expect(steps(gateway({ 'GET /v1/sessions/cs%201': [no(503)] }).rest)).rejects.toThrow('No.')
  })
  it('keeps the place of an event that Gateway did not keep', async () => {
    const events = [{ seq: 8, at: 5, body: '{"kind":"text","text":"Hi"}' }, { seq: 9, at: 6, body: null }, { seq: 10, body: '{not json' }]
    expect(await steps(gateway({ 'GET /v1/sessions/cs%201': [place], [page]: [{ enabled: true, events }] }).rest)).toEqual({ kind: 'read', more: false, events: [{ seq: 8, at: 5, body: { kind: 'text', text: 'Hi' } }, { seq: 9, at: 6, body: null }] })
  })
  it('says when the machine keeps no history', async () => {
    expect(await steps(gateway({ 'GET /v1/sessions/cs%201': [place], [page]: [{ enabled: false }] }).rest)).toEqual({ kind: 'closed', why: 'history_off' })
  })
})

describe('the calls', () => {
  it('makes a bot in the cloud, once', async () => {
    const { rest, asked } = gateway({ 'POST /v1/bots': [{ id: 'b' }] })
    await bots['bots.create']!({ name: 'A', job: 'B', owner: 'company', agent: 'codex', projects: [] }, rest)
    expect(asked[0]![1]).toEqual({ name: 'A', job: 'B', ownerKind: 'company', agent: 'codex', runsOn: 'cloud' })
    expect(asked[0]![2]).toHaveProperty('Idempotency-Key')
  })
  it('one that is gone is not there, and counts as deleted', async () => {
    expect(await bots['bots.get']!({ bot: 'b' }, gateway({ 'GET /v1/bots/b': [no(404)] }).rest)).toBeNull()
    await bots['bots.delete']!({ bot: 'b' }, gateway({ 'DELETE /v1/bots/b': [no(404)] }).rest)
    await expect(bots['bots.delete']!({ bot: 'b' }, gateway({ 'DELETE /v1/bots/b': [no(403)] }).rest)).rejects.toThrow()
  })
  it('sends a message under the key it was given, so a second try is the same message', async () => {
    const { rest, asked } = gateway({ 'POST /v1/bots/b/sessions/c/messages': [{ id: 'r' }] })
    await bots['bots.send']!({ bot: 'b', chat: 'c', text: 'Hi', key: 'k1' }, rest)
    expect(asked[0]).toEqual(['POST /v1/bots/b/sessions/c/messages', { text: 'Hi' }, { 'Idempotency-Key': 'k1' }])
  })
  it('knows a Gateway that pages from one that does not', async () => {
    const path = 'GET /v1/bots/b/runs?limit=20'
    expect(await bots['bots.runs']!({ bot: 'b', limit: 20 }, gateway({ [path]: [{ runs: [], nextBefore: null }] }).rest)).toEqual({ runs: [], cursor: true })
    expect(await bots['bots.runs']!({ bot: 'b', limit: 20 }, gateway({ [path]: [{ runs: [{ id: 'r' }] }] }).rest)).toMatchObject({ cursor: false })
  })
  it('reads every page of the channels, without the private talks, and stops at a page that names itself', async () => {
    const path = 'POST /v1/connectors/slack/channels/read'
    const { rest, asked } = gateway({ [path]: [{ channels: [{ id: 'C2', name: 'ops' }, { id: 'D1', name: 'sam', is_im: true }], next: 'p2' }, { channels: [{ id: 'C1', name: 'dev' }], next: 'p2' }] })
    expect(await bots['bots.slackChannels']!(undefined, rest)).toEqual([{ id: 'C1', name: 'dev' }, { id: 'C2', name: 'ops' }])
    expect(asked).toHaveLength(2)
  })
})
