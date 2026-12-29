import { timeIn } from '../data'
import { contextOf, decide, edited, holdOf, nexusOf, MODELS } from '../nexus'
import { part, Refused, type Request, type Routes } from '../routes'
import type { World } from '../world'
import { agentAccounts } from './connections'

// The agent service beside Gateway, under one address here. `POST /v1/agent/ask` is in ./privateAsk.

const none = (what: string) => new Refused(404, 'not_found', `No ${what} here.`)
const runsOn = (world: World) => part(world, 'runsOn', () => ({ runsOn: 'cloud', allowed: ['cloud', 'this-computer'] }))
const meetings = (world: World) => part(world, 'meetings', () => ({ autoJoin: 'off', externalGuests: 'allowed', effective: { autoJoin: 'off', externalGuests: 'allowed' } }))
const talk = ({ world, params }: Request) => {
  const found = nexusOf(world).talks.find(({ id }) => id === params.id)
  if (!found) throw none('conversation')
  return found
}
/** What its service says it can look for. */
const can = (world: Request['world']) => ({ ...(nexusOf(world).finds && { find: true }), ...(nexusOf(world).look !== undefined && { look: true }) })
const lookOf = (world: Request['world']) => {
  const { look } = nexusOf(world)
  if (look === undefined) throw new Refused(503, 'routines_off', 'This service keeps no routines.')
  return look
}
const routineOf = ({ id, conversation, at }: NonNullable<ReturnType<typeof lookOf>>) => ({ id, title: 'Look for work', schedule: { at, days: ['mon', 'tue', 'wed', 'thu', 'fri'], timezone: 'UTC' }, look: { conversation }, lastRun: null })
const watchesOf = ({ world }: Request) => {
  const { watches } = nexusOf(world)
  if (!watches) throw new Refused(503, 'watches_off', 'This service keeps no watches.')
  return watches
}
const watch = (request: Request) => {
  const found = watchesOf(request).find(({ id }) => id === request.params.id)
  if (!found) throw new Refused(404, 'watch_gone', 'That watch is gone.')
  return found
}
const vaultOf = ({ world }: Request) => {
  const { vault } = nexusOf(world)
  if (!vault) throw new Refused(503, 'vault_off', 'No password manager or card is linked to Nexus here yet.')
  return vault
}
const decideLogin = (request: Request, yes: boolean) => {
  const { view, uses } = vaultOf(request)
  const at = view.asks.findIndex(({ id }) => id === request.params.id)
  if (at < 0) throw new Refused(410, 'ask_gone', 'That request is no longer waiting. Ask Nexus again.')
  const { for: length } = request.body as { for?: string }
  wants(yes ? length === 'once' || length === 'until' : length === undefined, 'Send for: once or until.')
  const [ask] = view.asks.splice(at, 1)
  uses.unshift({ at: timeIn(request.world), what: `${ask!.login.name}: ${ask!.task}`, with: ask!.manager, approved: yes ? 'You, in Nexus' : null, result: yes ? 'Approved' : 'Declined', outcome: yes ? 'approved' : 'refused' })
  if (yes && length === 'until') Object.assign(view.logins.find(({ id }) => id === ask!.login.id) ?? {}, { grant: { kind: 'until', until: ask!.until } })
  return { vault: view, decided: yes ? 'approved' : 'declined' }
}
const note = ({ world, params }: Request) => {
  const { notes } = nexusOf(world)
  const at = notes.findIndex(({ id }) => id === params.id)
  if (at < 0) throw none('note')
  return { notes, at }
}
const relay = ({ world, params }: Request, at: string | null) => {
  const { children } = nexusOf(world)
  if (!(params.id! in children)) throw new Refused(409, 'not_assistant_child', 'Nexus did not start this session.')
  return { id: params.id, takenOverAt: (children[params.id!] = at) }
}
const wants = (ok: boolean, detail: string) => {
  if (!ok) throw new Refused(400, 'bad_request', detail)
}
const approvals = ({ world }: Request) => {
  const { signs, tiers, own, rules, trust } = nexusOf(world).approvals
  const order = ['never', 'ask_first', 'replies', 'trusted']
  return { ...(signs !== undefined && { signMessages: signs }), tiers, spendLimitUsd: own ?? '50.00', ownLine: own !== null, defaultSpendLimitUsd: '50.00', maxSpendLimitUsd: '200.00', rules, expiresAfterMinutes: 30, trustCap: 'replies', trust: Object.entries(trust).map(([userId, level]) => ({ userId, level, effective: order.indexOf(level) > 2 ? 'replies' : level, since: timeIn(world) })) }
}
const pause = ({ world }: Request) => {
  const { pausedAt } = nexusOf(world)
  return { paused: pausedAt !== null, ...(pausedAt && { pausedAt }) }
}

export default {
  'GET /v1/agent/conversations': ({ world, query }) => {
    const { many, talks } = nexusOf(world)
    if (!many) throw none('list of conversations')
    return { conversations: talks.filter(({ archived }) => !archived || query.get('archived') === 'true').map(({ id, title, updatedAt, unread, archived }) => ({ id, title, updatedAt, unread: unread === true, ...(archived && { archived }) })), next: null }
  },
  'GET /v1/agent/conversations/:id': (request) => {
    const { unanswered } = nexusOf(request.world)
    return { conversation: request.params.id, displayTurns: talk(request).turns, ...(unanswered && { unanswered: unanswered.filter(({ talk }) => talk === request.params.id).map(({ talk: _, ...one }) => one) }) }
  },
  'DELETE /v1/agent/conversations/:id': (request) => {
    const { many, talks } = nexusOf(request.world)
    if (!many) throw new Refused(503, 'conversations_delete_off', 'Conversations cannot be deleted here yet. Nothing was deleted.')
    talks.splice(talks.indexOf(talk(request)), 1)
    return { conversation: request.params.id, deleted: true }
  },
  'POST /v1/agent/conversations/:id/read': (request) => void (talk(request).unread = false),
  // As Gateway: its own id from then on, and the words stay.
  'POST /v1/agent/conversations/:id/archive': (request) => void Object.assign(talk(request), { id: `conv_${request.params.id}`, archived: true }),
  'POST /v1/agent/conversations/:id/compact': (request) => {
    const { turns } = talk(request)
    const compacted = turns.length > 2
    if (compacted) turns.push({ role: 'assistant', text: '', at: new Date().toISOString(), compaction: true })
    return { compacted }
  },

  'POST /v1/agent/writes/:card/approve': ({ world, params, body }) => decide(world, params.card!, true, (body as { always?: boolean }).always === true),
  'POST /v1/agent/writes/:card/decline': ({ world, params }) => decide(world, params.card!, false, false),
  'PATCH /v1/agent/writes/:card': ({ world, params, body }) => edited(world, params.card!, (body as { arguments: Record<string, unknown> }).arguments),
  'GET /v1/agents/conversations/:id/children': ({ world }) => ({
    children: Object.entries(nexusOf(world).children).map(([id, takenOverAt]) => ({ id, title: 'Make the sync test stable', agent: 'claude', model: 'claude-opus-5-6', payer: 'credits', repo: 'acme/docs', lifecycle: 'running', error: null, takenOverAt, prompt: null })),
  }),
  'POST /v1/sessions/:id/take-over': (request) => relay(request, timeIn(request.world)),
  'POST /v1/sessions/:id/hand-back': (request) => relay(request, null),
  'GET /v1/connector-holds/:id': ({ world, params }) => holdOf(world, params.id!),
  'POST /v1/connector-holds/:id/cancel': ({ world, params }) => holdOf(world, params.id!, true),

  'GET /v1/agent/runs-on': ({ world }) => runsOn(world),
  'PUT /v1/agent/runs-on': ({ world, body }) => {
    const { runsOn: place } = body as { runsOn: string }
    const now = runsOn(world)
    if (!now.allowed.includes(place)) throw new Refused(422, 'runs_on_not_allowed', 'Your organization does not allow that place.')
    return Object.assign(now, { runsOn: place })
  },
  'GET /v1/agents/profiles': ({ world }) => ({ data: part(world, 'profiles', (): Record<string, unknown>[] => []) }),
  'POST /v1/agents/profiles': ({ world, body }) => {
    const made = { id: 'agp_mine', owner: 'person', ...(body as object) }
    part(world, 'profiles', (): Record<string, unknown>[] => []).push(made)
    return made
  },
  'PUT /v1/agents/profiles/:id': ({ world, params, body }) => {
    const found = part(world, 'profiles', (): Record<string, unknown>[] => []).find((one) => one.id === params.id)
    if (!found) throw new Refused(404, 'agent_profile_not_found', 'No such profile.')
    return Object.assign(found, body)
  },
  'GET /v1/meetings/status': () => ({ enabled: true }),
  'GET /v1/meetings/settings': ({ world }) => meetings(world),
  'PUT /v1/meetings/settings': ({ world, body }) => {
    const now = Object.assign(meetings(world), body)
    return Object.assign(now, { effective: { autoJoin: now.autoJoin, externalGuests: now.externalGuests } })
  },
  'GET /v1/agent/model': ({ world }) => ({ model: nexusOf(world).model, models: MODELS }),
  'PUT /v1/agent/model': ({ world, body }) => {
    const { model } = body as { model: string }
    wants(['auto', 'fast', 'best'].includes(model) || MODELS.some(({ id }) => id === model), 'Nexus knows no model with this name.')
    return { model: (nexusOf(world).model = model), models: MODELS }
  },

  'GET /v1/agent/context': ({ world }) => contextOf(world),

  'GET /v1/agent/brief/today': ({ world }) => {
    const { brief } = nexusOf(world)
    if (!brief) throw new Refused(503, 'brief_off', 'This service writes no brief.')
    return { brief: { day: timeIn(world).slice(0, 10), at: timeIn(world, -12), lang: 'en', ...brief } }
  },
  'GET /v1/agent/intro': ({ world }) =>
    nexusOf(world).greeted
      ? { firstOpen: false, ...can(world) }
      : { firstOpen: true, ...can(world), line: 'What can I take off your plate?', starters: ['What is left today?', 'Which issues wait for me?', 'What did I spend this week?'], reads: ['Gmail', 'Google Calendar', 'GitHub'], accounts: true, discover: true },
  'POST /v1/agent/intro/seen': ({ world }) => {
    nexusOf(world).greeted = true
    return { seen: true }
  },

  'GET /v1/agent/memory': ({ world }) => {
    const { notes, learning } = nexusOf(world)
    return { notes, savedModel: 'auto', learning: { paused: !learning, pausedAt: learning ? null : timeIn(world) }, controls: true }
  },
  'DELETE /v1/agent/memory': ({ world }) => ({ forgotten: nexusOf(world).notes.splice(0).length }),
  'POST /v1/agent/memory/notes': ({ world, body }) => {
    const text = (body as { text?: string }).text?.trim() ?? ''
    wants(text.length > 0 && text.length <= 600, 'A note is 1 to 600 characters.')
    const { notes } = nexusOf(world)
    if (notes.length >= 50) throw new Refused(409, 'memory_full', 'Memory is full.')
    const made = { id: `note_${Date.now()}`, text, createdAt: timeIn(world), audience: 'dm' as const, source: { kind: 'added' } }
    notes.unshift(made)
    return { note: made }
  },
  'PATCH /v1/agent/memory/notes/:id': (request) => {
    const { notes, at } = note(request)
    return { note: (notes[at] = { ...notes[at]!, text: (request.body as { text: string }).text, editedAt: timeIn(request.world) }) }
  },
  'DELETE /v1/agent/memory/notes/:id': (request) => {
    const { notes, at } = note(request)
    return { forgotten: notes.splice(at, 1).length }
  },
  'PUT /v1/agent/memory/learning': ({ world, body }) => {
    const paused = (body as { paused: boolean }).paused
    nexusOf(world).learning = !paused
    return { learning: { paused, pausedAt: paused ? timeIn(world) : null } }
  },
  'POST /v1/agent/memory/import': ({ world, body }) => {
    const { from, notes: asked } = body as { from: string; notes: { text: string; kind?: string }[] }
    const { notes } = nexusOf(world)
    if (notes.length + asked.length > 50) throw new Refused(409, 'memory_full', 'Memory is full.')
    const id = `imp_${Date.now()}`
    const added = asked.map((one, n) => ({ id: `${id}_${n}`, ...one, createdAt: timeIn(world), audience: 'dm' as const, source: { kind: 'imported', from, import: id } }))
    notes.unshift(...added)
    return { import: { id, from, at: timeIn(world) }, added, skipped: [] }
  },
  'DELETE /v1/agent/memory/imports/:id': ({ world, params }) => {
    const { notes } = nexusOf(world)
    const left = notes.filter(({ source }) => source?.import !== params.id)
    const forgotten = notes.length - left.length
    notes.splice(0, notes.length, ...left)
    return { forgotten }
  },

  'GET /v1/agent/compaction': ({ world }) => {
    const { summarizes } = nexusOf(world)
    if (summarizes === undefined) throw none('setting')
    return { enabled: summarizes }
  },
  'PUT /v1/agent/compaction': ({ world, body }) => ({ enabled: (nexusOf(world).summarizes = (body as { enabled: boolean }).enabled) }),

  'GET /v1/agent/approvals/settings': approvals,
  'PUT /v1/agent/approvals/settings': (request) => {
    const { spendLimitUsd, trust, signMessages } = request.body as { signMessages?: boolean; spendLimitUsd?: string | null; trust?: Record<string, string> }
    const mine = nexusOf(request.world).approvals
    if (spendLimitUsd !== undefined) {
      wants(spendLimitUsd === null || Number(spendLimitUsd) <= 200, 'Your organization allows $200 at most.')
      mine.own = spendLimitUsd === null ? null : Number(spendLimitUsd).toFixed(2)
    }
    if (trust) Object.assign(mine.trust, trust)
    if (signMessages !== undefined) mine.signs = signMessages
    return approvals(request)
  },
  'DELETE /v1/agent/approvals/rules': ({ world }) => ({ revoked: nexusOf(world).approvals.rules.splice(0).length }),
  'DELETE /v1/agent/approvals/rules/:id': ({ world, params }) => {
    const { rules } = nexusOf(world).approvals
    const at = rules.findIndex(({ id }) => id === params.id)
    if (at < 0) throw none('rule')
    return { revoked: rules.splice(at, 1).length }
  },

  'GET /v1/agent/pause': pause,
  'PUT /v1/agent/pause': (request) => {
    nexusOf(request.world).pausedAt = (request.body as { paused: boolean }).paused ? timeIn(request.world) : null
    return pause(request)
  },
  'GET /v1/agent/privacy': (request) => ({ pause: pause(request), links: nexusOf(request.world).links, accounts: agentAccounts(request.world) }),
  'POST /v1/agent/revoke': ({ world, body }) => {
    wants((body as { confirm?: boolean }).confirm === true, 'Send confirm: true.')
    return { links: { ended: nexusOf(world).links.splice(0), failed: [] }, accounts: { disconnected: (body as { accounts?: boolean }).accounts ? [{ connector: 'gmail', account: 'sam@example.com' }, { connector: 'google-calendar', account: 'sam@example.com' }] : [], failed: [] } }
  },

  'GET /v1/agent/vault': (request) => vaultOf(request).view,
  'GET /v1/agent/vault/activity': (request) => ({ entries: vaultOf(request).uses }),
  'PUT /v1/agent/vault/logins/:id': (request) => {
    const { view } = vaultOf(request)
    const { grant } = request.body as { grant?: string }
    wants(grant === 'each_use' || grant === 'none', 'Send grant: each_use or none.')
    const login = view.logins.find(({ id }) => id === request.params.id)
    if (!login) throw none('login')
    const stopped = grant === 'none' && login.lastUsed ? 1 : 0
    login.grant = grant === 'none' ? null : { kind: 'each_use' }
    return { vault: view, stopped }
  },
  'PUT /v1/agent/vault/card': (request) => {
    const { view } = vaultOf(request)
    if (!view.card) throw none('card')
    view.card.state = (request.body as { frozen: boolean }).frozen ? 'frozen' : 'active'
    return { vault: view }
  },
  'POST /v1/agent/vault/asks/:id/approve': (request) => decideLogin(request, true),
  'POST /v1/agent/vault/asks/:id/decline': (request) => decideLogin(request, false),

  'GET /v1/agent/routines': ({ world }) => {
    const { look, routines } = nexusOf(world)
    if (look === undefined && !routines) throw new Refused(503, 'routines_off', 'This service keeps no routines.')
    return { routines: [...(look ? [routineOf(look)] : []), ...(routines ?? []).map(({ routine, runs }) => ({ ...routine, lastRun: runs[0] ?? null }))], max: 10 }
  },
  'GET /v1/agent/routines/:id': ({ world, params }) => {
    const found = nexusOf(world).routines?.find(({ routine }) => routine.id === params.id)
    if (!found) throw none('routine')
    // The run that the yes started ends by the next look at it.
    const answer = { routine: { ...found.routine, lastRun: found.runs[0] ?? null }, runs: [...found.runs] }
    if (!found.runs.length) found.runs.push({ at: timeIn(world), outcome: 'done', text: 'PR #482 has **one open comment**. Nothing else waits.', dry: true })
    return answer
  },
  'POST /v1/agent/routines': (request) => {
    const { look, ...proposal } = request.body as { schedule: { at: string; days: string[]; timezone: string }; look?: { conversation: string } }
    const nexus = nexusOf(request.world)
    if (!look) {
      if (!nexus.routines) throw new Refused(503, 'routines_off', 'This service keeps no routines.')
      if (nexus.routines.length >= 3) throw new Refused(409, 'routines_full', 'You keep the most routines already.')
      const routine = { id: `r${nexus.routines.length + 11}`, ...proposal, nextRunAt: timeIn(request.world, 900), paused: false, since: timeIn(request.world) }
      nexus.routines.push({ routine, runs: [] })
      return { routine: { ...routine, lastRun: null } }
    }
    lookOf(request.world)
    if (proposal.schedule.days.length !== 5 || !proposal.schedule.timezone || !look.conversation) throw new Refused(400, 'bad_request', 'That is no morning look.')
    return { routine: routineOf((nexus.look ??= { id: 'r1', conversation: look.conversation, at: proposal.schedule.at })) }
  },
  'DELETE /v1/agent/routines/:id': ({ world, params }) => {
    const nexus = nexusOf(world)
    const kept = nexus.routines?.findIndex(({ routine }) => routine.id === params.id) ?? -1
    if (kept >= 0) nexus.routines!.splice(kept, 1)
    else if (nexus.look?.id === params.id) nexus.look = null
    else throw new Refused(404, 'routine_gone', 'That routine is gone.')
    return { deleted: true }
  },

  'GET /v1/agent/watches': (request) => ({ watches: watchesOf(request), max: 20 }),
  'GET /v1/agent/watches/:id': (request) => ({ watch: watch(request), history: [watch(request).lastFired].filter(Boolean) }),
  'POST /v1/agent/watches': (request) => {
    const { quietHours: _quiet, days, ...proposal } = request.body as Record<string, unknown>
    const watches = watchesOf(request)
    const { repo, number } = proposal.target as { repo?: string; number?: number }
    const made = { id: `w${watches.length + 1}`, title: null, ...proposal, until: timeIn(request.world, Number(days) * 1440), paused: false, since: timeIn(request.world), link: repo ? `https://github.com/${repo}/pull/${number}` : 'https://nexus.inc/app/acme/usage', lastFired: null }
    watches.unshift(made)
    return { watch: made }
  },
  'PATCH /v1/agent/watches/:id': (request) => {
    const { days, ...change } = request.body as Record<string, unknown>
    return { watch: Object.assign(watch(request), change, days !== undefined && { until: timeIn(request.world, Number(days) * 1440) }) }
  },
  'DELETE /v1/agent/watches/:id': (request) => {
    const watches = watchesOf(request)
    watches.splice(watches.indexOf(watch(request)), 1)
    return { deleted: request.params.id }
  },
} satisfies Routes
