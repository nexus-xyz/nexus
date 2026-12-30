import { expect, it, vi } from 'vitest'
import type { PlanApproval, PlansView } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'

vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }), call: async () => null, on: () => () => {} }))
const { changed, choicesFor, folderFor, forgetChoices, goesNow, lastWorkedIn, opensWith, savedProject, useChosen, usePicked, wishOf } = await import('./start')
const { payOf, sawPayer } = await import('./startWith')

it('keeps what was picked for its own project only, until the session starts', () => {
  expect(choicesFor({ model: 'opus', of: 'a' }, 'a')).toEqual({ model: 'opus' })
  // A link or "Move to" picks before any project is chosen: it counts where it lands.
  expect(choicesFor({ model: 'opus' }, 'b')).toEqual({ model: 'opus' })
  expect(choicesFor({ base: 'release', of: 'a' }, 'b')).toEqual({})
  useChosen.setState({ model: 'opus' })
  usePicked.setState({ section: 's', cloud: true })
  forgetChoices()
  expect(useChosen.getState()).toEqual({})
  expect(usePicked.getState()).toEqual({ cloud: false, section: undefined })
})

it('starts in the project the person last wrote in, when they picked none', () => {
  const row = (project: string | null, actedAt: string | null, more = {}) => ({ row: { project, actedAt, archived: false, createdAt: '2026-12-01T00:00:00Z', ...more } })
  const tied = [row('cloud', null), row('local', null)]
  expect(lastWorkedIn(tied, 'local')).toBe('local')
  expect(lastWorkedIn(tied.reverse(), 'local')).toBe('local')
  expect(lastWorkedIn([])).toBeUndefined()
  expect(lastWorkedIn([row('a', '2026-12-02T00:00:00Z'), row('b', '2026-12-04T00:00:00Z'), row(null, '2026-12-05T00:00:00Z'), row('c', '2026-12-06T00:00:00Z', { archived: true })])).toBe('b')
  expect(lastWorkedIn([row('a', null, { createdAt: '2026-12-03T00:00:00Z' }), row('b', '2026-12-02T00:00:00Z')])).toBe('a')
})

it('names the same project from the lists of the last run, or none', () => {
  const saved = {
    sessions: [{ id: '1', title: '', server: 'local' as const, project: 'a', at: 2 }, { id: '2', title: '', server: 'cloud' as const, project: 'b', at: 5 }, { id: '3', title: '', server: 'cloud' as const }],
    projects: ['a', 'b', 'c'].map((id) => ({ id, name: id, server: 'local' as const })),
  }
  expect(savedProject(saved, undefined, '')?.id).toBe('b')
  expect(savedProject(saved, undefined, 'c')?.id).toBe('c')
  expect(savedProject(saved, undefined, 'gone')?.id).toBe('b')
  expect(savedProject(saved, 'a', 'c')?.id).toBe('a')
  // A link to one that is not known here shows no other one instead.
  expect(savedProject(saved, 'gone', 'c')).toBeUndefined()
  expect(savedProject(saved, undefined, 'none')).toBeUndefined()
  expect(savedProject({ sessions: [], projects: saved.projects }, undefined, '')).toBeUndefined()
})

it('opens with the last project, else where they worked, else the first', () => {
  const projects = ['a', 'b', 'c'].map((id) => ({ id }))
  const opens = (more: Partial<Parameters<typeof opensWith>[1]>) => opensWith(projects, { last: '', ...more })?.id
  expect([opens({}), opens({ last: 'b' }), opens({ recent: 'c' }), opens({ last: 'none' })]).toEqual(['a', 'b', 'c', undefined])
  // Nothing stands in for one that the list does not have yet.
  expect(opens({ last: 'gone', comes: true })).toBeUndefined()
})

it('sends what was sent before the lists were in, when it is clear where', () => {
  const projects = ['a', 'b'].map((id) => ({ id }))
  const goes = (shown: string | undefined, now: string | undefined, more: Partial<Parameters<typeof goesNow>[3]> = {}, all = projects) => goesNow(shown, now, all, { last: '', recent: '', ...more })
  // It goes where they saw it go, and never to another one, however likely.
  expect([goes('b', 'b'), goes('b', 'a', { last: 'a' }), goes('b', undefined)]).toEqual([true, false, false])
  // None was shown. The one they mean without saying it: of the address, the last one, where they worked, the only one.
  expect([goes(undefined, 'a', { asked: 'a', last: 'b' }), goes(undefined, 'b', { last: 'b', recent: 'a' }), goes(undefined, 'b', { recent: 'b' }), goes(undefined, 'a', {}, [{ id: 'a' }]), goes(undefined, undefined, {}, []), goes(undefined, undefined, { last: 'none' })]).toEqual([true, true, true, true, true, true])
  // Another one stands in for one that is gone, or the first of many: that is for them to say.
  expect([goes(undefined, 'b', { asked: 'gone', last: 'b' }), goes(undefined, 'a', { last: 'gone', recent: 'a' }), goes(undefined, 'a')]).toEqual([false, false, false])
})

it('in the cloud the usual payer pays, and never another one without a word', () => {
  const access = (route: string, plansAllowed = true) => ({ plansAllowed, agents: [{ agent: 'claude', route }] }) as unknown as AgentAccess
  const login = (id: string) => ({ id, agent: 'claude', kept: 'server' }) as PlanApproval
  const view = (approvals: PlanApproval[], more: Partial<PlansView> = {}): PlansView => ({ approvals, approving: [], offers: { claude: 'on', codex: 'on' }, ...more })
  const plans = view([login('pln_1'), login('pln_2')])
  expect(payOf('claude', plans, access('subscription'), undefined)).toEqual({ kind: 'plan', login: 'pln_1' })
  expect(payOf('claude', plans, access('subscription'), 'pln_2')).toEqual({ kind: 'plan', login: 'pln_2' })
  expect(payOf('claude', plans, access('subscription'), null)).toEqual({ kind: 'nexus' })
  expect(payOf('claude', plans, access('gateway'), undefined)).toEqual({ kind: 'nexus' })
  // Not connected, or gone since it was picked: the person is asked.
  expect(payOf('claude', view([]), access('subscription'), undefined)).toEqual({ kind: 'connect' })
  expect(payOf('claude', plans, access('subscription'), 'pln_9')).toEqual({ kind: 'connect', other: true })
  // The server takes no plans, or the organization allows none: as ever.
  expect(payOf('claude', view([], { offers: { claude: 'off' } }), access('subscription'), undefined)).toEqual({ kind: 'nexus', untaken: true })
  expect(payOf('claude', view([]), access('subscription', false), undefined)).toEqual({ kind: 'nexus', untaken: true })
  // A connected one that cannot be used now: the person is asked.
  expect(payOf('claude', plans, access('subscription', false), undefined)).toEqual({ kind: 'off' })
  // Nothing is said to pay before it is known.
  // The organization has no key: only a plan can pay, whatever was picked or is usual.
  const keyless = (route: string, plansAllowed = true) => ({ plansAllowed, agents: [{ agent: 'claude', route, routes: [{ route: 'gateway', available: false }] }] }) as unknown as AgentAccess
  expect(payOf('claude', view([]), keyless('gateway'), undefined)).toEqual({ kind: 'connect' })
  expect(payOf('claude', view([]), keyless('subscription'), null)).toEqual({ kind: 'connect' })
  expect(payOf('claude', plans, keyless('gateway'), undefined)).toEqual({ kind: 'plan', login: 'pln_1' })
  // No plan can pay either: the start is sent, and the server says what is missing.
  expect(payOf('claude', plans, keyless('gateway', false), undefined)).toEqual({ kind: 'nexus', untaken: true })
  expect(payOf('claude', undefined, undefined, undefined)).toEqual({ kind: 'reading' })
  expect(payOf('claude', view([], { reading: true }), access('subscription'), undefined)).toEqual({ kind: 'reading' })
  expect(payOf('claude', view([], { unread: true }), access('subscription'), undefined)).toEqual({ kind: 'unknown' })
  expect(payOf('claude', view([login('pln_1')], { offers: { claude: 'off' } }), undefined, undefined)).toEqual({ kind: 'unknown' })
})

it('starts only on the payer that was on the screen', () => {
  const one = { agent: 'claude', pay: { kind: 'plan', login: 'pln_1' } as const }
  const nexus = { agent: 'claude', pay: { kind: 'nexus' } as const }
  expect(sawPayer(one, one, undefined)).toBe(true)
  expect(sawPayer(nexus, { ...nexus, pay: { kind: 'nexus', untaken: true } }, undefined)).toBe(true)
  for (const other of [nexus, { ...one, pay: { kind: 'plan', login: 'pln_2' } as const }, { ...one, agent: 'codex' }, { agent: undefined, pay: undefined }]) expect(sawPayer(other, one, undefined)).toBe(false)
  // It was picked by itself, a moment before the tray followed.
  expect(sawPayer(nexus, one, 'pln_1')).toBe(true)
})

it('drops who pays with the place it was picked for', () => {
  expect(changed({ where: { kind: 'local' }, provider: 'subscription:claude:own' }, { where: { kind: 'cloud' } })).toEqual({ where: { kind: 'cloud' } })
  expect(changed({ where: { kind: 'cloud' }, plan: 'pln_1' }, { where: { kind: 'cloud', machine: 'm' } })).toEqual({ where: { kind: 'cloud', machine: 'm' }, plan: 'pln_1' })
})

it('drops the model, effort and permissions of the agent before', () => {
  expect(changed({ agent: 'claude', model: 'opus', effort: 'high', mode: 'plan', worktree: false }, { agent: 'codex', effort: undefined })).toEqual({ agent: 'codex', worktree: false })
  // Empty says "the default", so it stays.
  expect(Object.keys(changed({ effort: 'high' }, { effort: undefined }))).toEqual(['effort'])
})

it('names the account of one start with its agent, and drops it with the agent or the place', () => {
  const picked = { model: 'opus', account: { agent: 'claude', id: '' } }
  expect(wishOf(picked)).toEqual({ model: 'opus', agent: 'claude', planAccount: '' })
  expect(wishOf({ model: 'opus' })).toEqual({ model: 'opus' })
  expect(changed(picked, { effort: 'high' })).toEqual({ ...picked, effort: 'high' })
  expect(changed(picked, { agent: 'codex' })).toEqual({ agent: 'codex' })
  expect(changed({ ...picked, where: { kind: 'local' } }, { where: { kind: 'cloud' } })).toEqual({ model: 'opus', where: { kind: 'cloud' } })
  // Nexus credits instead.
  expect(wishOf(changed(picked, { provider: 'nexus', account: undefined }))).toEqual({ model: 'opus', provider: 'nexus' })
})

it('finds the folder of a cloud project on this computer by its repository only', () => {
  const at = (id: string, server: 'local' | 'cloud', ...repositories: string[]) => ({ id, server, repositories })
  const all = [at('cloud', 'cloud', 'github.com/acme/docs'), at('other', 'local', 'github.com/acme/web'), at('here', 'local', 'github.com/Acme/Docs')]
  expect(folderFor([{ name: 'acme/docs' }], all)?.id).toBe('here')
  expect(folderFor([], all)).toBeUndefined()
  expect(folderFor([{ name: 'acme/api' }], [...all, { id: 'old', server: 'local' as const }])).toBeUndefined()
})

it("an agent of the person's own goes with another agent, model or place, and no server is asked with it", () => {
  const own = { id: 'local-1', name: 'Hermes' }
  expect(wishOf({ own, worktree: false })).toEqual({ worktree: false })
  for (const change of [{ agent: 'claude' }, { model: 'opus' }, { where: { kind: 'cloud' as const } }]) expect(changed({ own }, change)).not.toHaveProperty('own')
  expect(changed({ own }, { section: undefined } as never)).toMatchObject({ own })
})
