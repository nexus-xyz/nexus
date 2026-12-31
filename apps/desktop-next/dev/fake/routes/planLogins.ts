import { part, Refused, type Routes } from '../routes'

// The plan logins that the server keeps (`/v1/plan-logins`). A world turns the makers on:
// `rest: { planLogins: { claude: 'on', chatgpt: 'on' } }`, and those that it leaves out are off. A world without
// `planLogins` is a server that has no such calls. This made-up Gateway keeps no Claude login: the ones that a world names
// stand for those that this device keeps (src/renderer/src/services/platform/plansSample.ts). `broken`: its place for logins does not work.

type Offer = 'on' | 'off' | 'organization' | 'own_cloud' | 'something_new'
interface Device {
  id: string
  name: string | null
  app: string | null
  signedInAt: string
  allowedAt: string | null
  /** The one that asks. */
  thisDevice?: boolean
  sessions: { id: string; title: string | null }[]
}
interface Login {
  id: string
  maker: 'claude' | 'chatgpt'
  email: string | null
  label: string | null
  plan: string | null
  state: 'ready' | 'reconnect'
  connectedAt: string
}
/** Bob's public half in RFC 7748, section 6.1: no secret. */
const RFC_7748_BOB = '3p7bfXt9wbTTW2HC7OQ1' + 'Nz-DQ8hbeGdNrfx-FG-IK08'
const MAKERS = ['claude', 'chatgpt'] as const
const make = () => ({ claude: 'off' as Offer, chatgpt: 'off' as Offer, logins: [] as Login[], attempts: {} as Record<string, number>, made: 0, again: undefined as string | undefined, broken: false, starts: {} as Record<string, string | null>, sessions: {} as Record<string, { loginId: string; canChange: boolean }>, /** What each machine took, sealed, and the key it is sealed to: no secret, RFC 7748 has the other half. */ given: {} as Record<string, string>, key: RFC_7748_BOB, /** This device has no yes yet. */ confirm: false, devices: [] as Device[],
  /** Open sessions on a login that none of the devices started. */ others: [] as Device['sessions'],
  /** Stopped with all the others: they get no login again. */ cut: [] as string[],
  /** The next start is one that the server had before: the session it made, or null for none. */ before: undefined as string | null | undefined,
  /** The next start was under way when its person stopped everything. */ late: false })
type Part = ReturnType<typeof make>
const of = (world: Parameters<typeof part>[0]): Part => {
  if (!world.rest?.planLogins) throw new Refused(404, 'not_found', 'no such route')
  const kept = part<Partial<Part>>(world, 'planLogins', make)
  Object.assign(kept, { ...make(), ...kept })
  if (kept.broken) throw new Refused(503, 'not_configured', 'Plan logins are not set up on this Gateway')
  return kept as Part
}
function allowed(kept: Part, maker: (typeof MAKERS)[number]) {
  if (kept[maker] === 'off') throw new Refused(403, 'plan_logins_off', `${maker === 'claude' ? 'Claude' : 'ChatGPT'} plans are off for cloud sessions right now`)
  if (kept[maker] === 'organization') throw new Refused(403, 'agent_subscriptions_off', 'Your organization turned personal plans off for agents')
}
const PAGE = '/device/plan-logins?org=org_acme&device=tok_here'
const pageAt = (headers: Record<string, string | string[] | undefined>) => `http://${String(headers.host ?? 'localhost')}${PAGE}`
/** Every use of a login wants the person's yes for this device first. The list, a disconnect and a cancel do not. */
function yes(kept: Part, headers: Record<string, string | string[] | undefined>) {
  if (kept.confirm) throw new Refused(403, 'plan_login_confirm_device', 'Allow this device to use your Claude and ChatGPT plans, in Nexus on the web', { nexus: { confirmUrl: pageAt(headers) } })
}
const stoppedAll = () => new Refused(409, 'plan_login_session_stopped', 'You stopped your sessions on a Claude or ChatGPT login. Start a new session to continue')
const onLogins = (kept: Part) => [...kept.devices.flatMap(({ sessions }) => sessions), ...kept.others].filter(({ id }) => !kept.cut.includes(id))
/** Every session on a login, whoever started it. The second one of a world does not stop. */
function stopAll(kept: Part) {
  const ids = onLogins(kept).map(({ id }) => id)
  const failed = ids.slice(1, 2)
  kept.cut.push(...ids.filter((id) => !failed.includes(id)))
  return { stopped: ids.filter((id) => !failed.includes(id)), failed }
}
const otherStart = (sessionId: string | null) => new Refused(409, 'plan_login_other_start', 'This start was sent before, so it cannot take this plan login now. Start a new session to use it', { nexus: { sessionId } })
const view = (kept: Part, headers: Record<string, string | string[] | undefined>) => ({ confirmUrl: kept.confirm ? pageAt(headers) : null, makers: MAKERS.map((maker) => ({ maker, offer: kept[maker] })), logins: kept.logins })
const missing = () => new Refused(404, 'plan_login_not_found', 'no such login')
/** The login that a session of `agent` can run on now. */
function usable(kept: Part, id: string, agent: string | undefined) {
  const login = kept.logins.find((one) => one.id === id)
  if (!login) throw missing()
  if ((login.maker === 'chatgpt' ? 'codex' : 'claude') !== agent) throw new Refused(400, 'plan_login_agent_mismatch', 'Claude Code runs on a Claude login, and Codex on a ChatGPT login')
  allowed(kept, login.maker)
  if (kept[login.maker] !== 'on') throw new Refused(403, 'plan_login_own_cloud', 'This organization runs its sessions on its own machines')
  if (login.state !== 'ready') throw new Refused(409, 'plan_login_reconnect', 'This login does not work now. In your settings, try it again or connect it again, or pick another')
}
/** The person's own app has the login: only Claude's. */
function onDevice(kept: Part, agent: string | undefined) {
  if (agent !== 'claude') throw new Refused(400, 'plan_login_agent_mismatch', 'Only a Claude session runs on the login of a device')
  allowed(kept, 'claude')
  if (kept.claude !== 'on') throw new Refused(403, 'plan_login_own_cloud', 'This organization runs its sessions on its own machines')
}
/** The session whose machine takes a login from its person's app. */
function waits(world: Parameters<typeof part>[0], id: string, headers: Record<string, string | string[] | undefined>) {
  const kept = of(world)
  if (kept.sessions[id]?.loginId !== 'device') throw new Refused(404, 'no_plan_login', 'This session runs on no plan login of yours')
  yes(kept, headers)
  if (kept.cut.includes(id)) throw stoppedAll()
  onDevice(kept, 'claude')
  return kept
}
/** Looks until somebody typed the code. */
const LOOKS = 2

export default {
  // A start on the person's own plan. It answers a session that the world has already: only who pays is new.
  'POST /v1/sessions': async ({ world, body, headers }) => {
    const { payer, agent, prompt, idempotencyKey, planAccount } = body as Record<string, string>
    if (payer !== 'plan' || !prompt || !idempotencyKey) throw new Refused(400, 'payer_unsupported', 'a cloud session runs on Nexus credits: pick payer nexus')
    const id = world.cloud?.sessions?.[0]?.row.id
    if (world.rest?.planLogins) {
      const kept = of(world)
      const before = kept.starts[idempotencyKey]
      if (before !== undefined && before !== (planAccount ?? null)) throw otherStart(id ?? null)
      if (kept.before !== undefined) {
        const made = kept.before
        kept.before = undefined
        throw otherStart(made)
      }
      if (kept.late) {
        kept.late = false
        throw stoppedAll()
      }
      if (planAccount) yes(kept, headers)
      if (planAccount === 'device') onDevice(kept, agent)
      else if (planAccount) usable(kept, planAccount, agent)
      kept.starts[idempotencyKey] = planAccount ?? null
    }
    const made = (await world.startsInCloud?.(body as Record<string, string>)) ?? id
    if (world.rest?.planLogins && planAccount && made) of(world).sessions[made] = { loginId: planAccount, canChange: planAccount !== 'device' }
    return { id: made, payer, agent, state: 'starting' }
  },
  // A session that started without a login has none, and never gets one.
  'GET /v1/sessions/:id/plan-login': ({ world, params }) => {
    if (world.notTheirs?.includes(params.id!)) throw new Refused(404, 'session_not_found', 'No such session')
    return (world.rest?.planLogins ? of(world).sessions[params.id!] : undefined) ?? { loginId: null, canChange: false }
  },
  'PUT /v1/sessions/:id/plan-login': ({ world, params, body, headers }) => {
    const kept = of(world)
    yes(kept, headers)
    if (kept.cut.includes(params.id!)) throw stoppedAll()
    const now = kept.sessions[params.id!]
    if (!now?.canChange) throw new Refused(409, 'plan_login_start_only', 'You pick a Claude or ChatGPT login when a session starts. Start a new session to use this one')
    const { loginId } = body as { loginId: string }
    usable(kept, loginId, kept.logins.find(({ id }) => id === now.loginId)?.maker === 'chatgpt' ? 'codex' : 'claude')
    return (kept.sessions[params.id!] = { loginId, canChange: true })
  },
  'GET /v1/sessions/:id/plan-login/machine': ({ world, params, headers }) => {
    const kept = waits(world, params.id!, headers)
    return { machine: `cm_${params.id}`, key: kept.key, wanted: !kept.given[params.id!] }
  },
  'POST /v1/sessions/:id/plan-login/machine': ({ world, params, body, headers }) => {
    const kept = waits(world, params.id!, headers)
    const { sealed, ...other } = body as { sealed?: string }
    if (Object.keys(other).length || !/^[\w-]{1,5600}$/.test(sealed ?? '')) throw new Refused(400, 'plan_login_body_invalid', 'the body is { sealed: base64url }')
    kept.given[params.id!] = sealed!
    world.loginArrives?.(params.id!)
  },
  // One from before them answers 404, which a browser writes to its console as an error. No maker at all reads the same.
  'GET /v1/plan-logins': ({ world, headers }) => (world.rest?.planLogins ? view(of(world), headers) : { makers: [], logins: [] }),
  // Not Gateway's: `npm run dev:web` has no host to approve Claude with, and no page ever sends a token, also no fake one.
  'POST /v1/plan-logins/sample': ({ world, body }) => {
    const kept = of(world)
    const { maker, email } = body as { maker: 'claude' | 'chatgpt'; email?: string }
    allowed(kept, maker)
    kept.logins.push({ id: `pln_${++kept.made}`, maker, email: null, label: email ?? null, plan: null, state: 'ready', connectedAt: new Date().toISOString() })
  },
  // Not Gateway's either: the person said yes on Nexus's page.
  'POST /v1/plan-logins/sample-yes': ({ world }) => void (of(world).confirm = false),
  'GET /v1/plan-logins/devices': ({ world }) => {
    if (!world.rest?.planLogins) return { devices: [], sessions: [] }
    const kept = of(world)
    const open = onLogins(kept)
    return { devices: kept.devices.map((one) => ({ thisDevice: false, askedFrom: null, ...one, sessions: one.sessions.filter((each) => open.includes(each)) })), sessions: open }
  },
  'POST /v1/plan-logins/stop-sessions': ({ world, headers }) => {
    const kept = of(world)
    yes(kept, headers)
    return stopAll(kept)
  },
  'POST /v1/plan-logins/devices/:id/remove': ({ world, params, body, headers }) => {
    const kept = of(world)
    yes(kept, headers)
    const one = kept.devices.find(({ id }) => id === params.id)
    if (!one) throw new Refused(404, 'plan_login_device_not_found', 'no such device')
    const answer = (body as { stopSessions?: boolean } | undefined)?.stopSessions ? stopAll(kept) : { stopped: [], failed: [] }
    kept.others.push(...one.sessions)
    kept.devices = kept.devices.filter((each) => each !== one)
    return answer
  },
  'POST /v1/plan-logins/chatgpt': ({ world, body, headers }) => {
    const kept = of(world)
    yes(kept, headers)
    allowed(kept, 'chatgpt')
    const { loginId } = (body ?? {}) as { loginId?: string }
    if (loginId && !kept.logins.some(({ id }) => id === loginId)) throw missing()
    kept.again = loginId
    const id = `pla_${++kept.made}`
    kept.attempts[id] = 0
    return { id, state: 'waiting', url: 'https://auth.openai.com/codex/device', code: 'NEXS-0420', expiresAt: new Date(Date.now() + 15 * 60_000).toISOString() }
  },
  'GET /v1/plan-logins/attempts/:id': ({ world, params }) => {
    const kept = of(world)
    const looks = kept.attempts[params.id!]
    if (looks === undefined) throw missing()
    const all = { id: params.id, url: 'https://auth.openai.com/codex/device', code: 'NEXS-0420', expiresAt: new Date(Date.now() + 14 * 60_000).toISOString() }
    if ((kept.attempts[params.id!] = looks + 1) < LOOKS) return { ...all, state: 'waiting' }
    delete kept.attempts[params.id!]
    const old = kept.logins.find(({ id }) => id === kept.again)
    if (old) old.state = 'ready'
    else kept.logins.push({ id: `pln_${++kept.made}`, maker: 'chatgpt', email: 'ana@acme.com', label: null, plan: 'plus', state: 'ready', connectedAt: new Date().toISOString() })
    return { ...all, url: null, code: null, state: 'connected', loginId: old?.id ?? `pln_${kept.made}`, error: null }
  },
  'DELETE /v1/plan-logins/attempts/:id': ({ world, params }) => void delete of(world).attempts[params.id!],
  'DELETE /v1/plan-logins/:id': ({ world, params }) => {
    // The one that the person's device keeps: only their machines hear of it.
    if (params.id === 'device') return
    const kept = of(world)
    const at = kept.logins.findIndex(({ id }) => id === params.id)
    if (at < 0) throw missing()
    kept.logins.splice(at, 1)
  },
} satisfies Routes
