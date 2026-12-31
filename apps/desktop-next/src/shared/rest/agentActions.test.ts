import { describe, expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import agentActions, { readGrants, readRequest } from './agentActions'
import { isActionRequest, limitsOf, outcomeWords, requestWords } from './agentActionsWords'

const grant = (state: string[], window = false, scope = 'own') => ({ state, window, scope })

describe('what Gateway says agents may do in the app', () => {
  it('drops actions this app does not know, and without `effective` nothing caps the own', () => {
    const grants = readGrants({ bots: grant(['session.archive', 'session.fly']), cloudSessions: { scope: 'galaxy' }, default: true })
    expect(grants.bots.state).toEqual(['session.archive'])
    expect(grants.cloudSessions).toEqual({ state: [], window: false, scope: 'own' })
    expect(grants.effective).toEqual({ bots: grants.bots, cloudSessions: grants.cloudSessions })
    expect(grants.organization).toBeNull()
  })

  it('marks what the organization keeps out of reach, from its ceiling or from what runs', () => {
    const grants = readGrants({
      bots: grant(['session.archive', 'project.archive'], true, 'team'),
      cloudSessions: grant(['session.archive'], true, 'team'),
      effective: { bots: grant(['session.archive']), cloudSessions: grant(['session.archive']) },
      organization: { bots: grant(['session.archive', 'session.pin']), cloudSessions: grant(['session.archive', 'project.pin'], true, 'team') },
    })
    const bots = limitsOf(grants, 'bots')
    expect([...bots.state]).toContain('project.archive')
    expect(bots.state.has('session.pin')).toBe(false)
    expect(bots.state.has('session.restore')).toBe(true)
    expect(bots).toMatchObject({ window: true, team: true })
    // The ceiling allows both, and still less runs: Gateway's answer wins.
    expect(limitsOf(grants, 'cloudSessions')).toMatchObject({ window: true, team: true })
    expect(limitsOf(grants, 'cloudSessions').state.has('project.pin')).toBe(false)
  })

  it('reads a server without the relay as none, and passes other refusals on', async () => {
    const refusing = (status: number) => ({ get: async () => Promise.reject(new GatewayError('No.', status, null, null)) }) as unknown as Rest
    expect(await agentActions['agentActions.grants']!(undefined, refusing(404))).toBeNull()
    expect(await agentActions['agentActions.grants']!(undefined, refusing(503))).toBeNull()
    await expect(agentActions['agentActions.grants']!(undefined, refusing(500))).rejects.toThrow('No.')
  })

  it('sends a partial change, and approves once with a key of its own', async () => {
    const asked: [string, unknown, unknown][] = []
    const rest = { put: async (path: string, body: unknown) => (asked.push([path, body, undefined]), { bots: grant(['session.pin']) }), post: async (path: string, body: unknown, headers: unknown) => (asked.push([path, body, headers]), { id: 'act_1', status: 'queued' }) } as unknown as Rest
    expect(await agentActions['agentActions.setGrants']!({ change: { bots: { window: true } } }, rest)).toMatchObject({ bots: { state: ['session.pin'] } })
    expect(await agentActions['agentActions.approve']!({ id: 'act/1' }, rest)).toMatchObject({ id: 'act_1', status: 'queued' })
    expect(asked[0]).toEqual(['/v1/policies/agent-actions', { bots: { window: true } }, undefined])
    expect(asked[1]![0]).toBe('/v1/actions/act%2F1/approve')
    expect(asked[1]![2]).toEqual({ 'Idempotency-Key': expect.any(String) })
  })
})

describe('how a request reads', () => {
  const request = (more: object) => readRequest({ id: 'act_1', status: 'awaiting_approval', action: 'session.archive', targets: ['a', 'b'], actor: { kind: 'bot_run', id: 'bot_1', name: 'Triage bot' }, ...more })

  it('says who wants what, and how many', () => {
    expect(requestWords(request({ targets: Array.from({ length: 7 }, (_, i) => `cs_${i}`) }))).toBe('Triage bot wants to archive 7 sessions')
    expect(requestWords(request({ action: 'project.pin', targets: ['pr_1'], actor: { kind: 'cloud_session' } }))).toBe('A cloud session wants to pin a project')
    expect(requestWords(request({ action: 'session.mark_read' }))).toBe('Triage bot wants to mark 2 sessions as read')
    expect(requestWords(request({ action: 'settings.open', targets: [] }))).toBe('Triage bot wants to open Settings')
    expect(requestWords(request({ action: 'session.teleport' }))).toBe('Triage bot wants to run session.teleport')
  })

  it('reads a status it does not know as unknown, never as waiting', () => {
    expect(request({ status: 'pondering' }).status).toBe('unknown')
    expect(outcomeWords(request({ status: 'pondering' }))?.tone).toBe('bad')
    expect(outcomeWords(request({}))).toBeUndefined()
  })

  it('tells done, queued, denied and other refusals apart', () => {
    expect(outcomeWords(request({ status: 'done' }))).toEqual({ text: 'Done', tone: 'good' })
    expect(outcomeWords(request({ status: 'queued' }))?.tone).toBe('waiting')
    expect(outcomeWords(request({ status: 'refused', reason: 'denied' }))?.text).toBe('Denied')
    expect(outcomeWords(request({ status: 'refused', reason: 'out_of_scope', message: 'Not your session.' }))?.text).toBe('Refused: Not your session.')
  })

  it('takes only action ids as requests of the relay', () => {
    expect(isActionRequest('act_1')).toBe(true)
    expect(isActionRequest('apr_1')).toBe(false)
    expect(isActionRequest(undefined)).toBe(false)
  })
})
