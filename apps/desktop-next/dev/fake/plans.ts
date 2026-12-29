import type { AgentStatus } from '../../src/shared/nexus-kit/protocol/types'
import type { World } from './world'

// Who can pay for what. The engine's fake has one list of payers for every agent, and keeps no payer on a session. A
// real engine lists them for each agent, and a session remembers its own: this adds that in a world with `agents`.

interface Frame {
  id?: number
  call?: string
  args?: Record<string, unknown>
  ok?: object
  error?: unknown
  event?: string
  payload?: unknown
}
interface Answer {
  start: { agent: { value: string }; provider: { value: string | null; from: string }; planAccount?: { value: string | null; from: string } }
  choices: { provider: { value: string; name: string }[] }
}
const NEXUS = 'nexus'
const plan = (agent: string) => `subscription:${agent}:own`
const STEERS = ['sendSessionMessage', 'answerSessionPrompt', 'configureSession', 'openTerminal', 'startFromSession']
const refusedStart = (message: string) => ({ error: { type: 'invalid_request_error', code: 'start_refused', message, param: 'planAccount' } })
const refused = (param: string, message: string) => ({ error: { type: 'invalid_request_error', code: 'invalid_request', message, param } })

export class Plans {
  #agents: readonly AgentStatus[]
  /** What each session was moved to. */
  readonly #sessions = new Map<string, { provider?: string; account?: string; planPaysFrom?: string; planCreditsUntil?: string; planAgent?: string }>()
  /** The sessions that no longer wait for a reset. */
  readonly #went = new Set<string>()

  /** The sign-in with a code that runs. The engine's fake ends only one that the person gives a code back to, so it runs
   *  that one, and the app sees the other. */
  #byCode?: string

  /** Asks the server itself. */
  send: (call: string, args: Record<string, unknown>) => void = () => {}
  /** Writes a line of the engine into the conversation. */
  notice: (session: string, text: string) => Promise<void> = async () => {}

  readonly #leaves: Map<string, string>

  constructor(private readonly world: World, agents = world.local?.agents) {
    this.#agents = agents ?? []
    this.#leaves = new Map(Object.entries(world.leaves ?? {}))
  }

  /** The engine's fake refuses another payer, so a world says that this one takes it. */
  get ownKey() {
    return !!this.world.ownKey
  }

  get nexusGoesOn() {
    return !!this.world.nexusGoesOn
  }

  /** The app's view of the agents: a code to type, and whose account the approved one is. */
  #approved(agents: AgentStatus[]) {
    const { approves } = this.world
    if (!approves) return
    for (const one of agents) {
      for (const account of one.accounts ?? []) if (account.state === 'signedIn' && !account.email) Object.assign(account, { email: 'ana@acme.com', plan: one.agent === 'codex' ? 'ChatGPT Plus' : 'Claude Max' })
      const { signIn } = one
      if (signIn?.state !== 'waiting') continue
      if (this.#byCode === one.agent) Object.assign(signIn, { mode: 'deviceCode', code: 'KQ7M-X2VD', codeEndsAt: new Date(Date.now() + 14 * 60_000).toISOString(), takesCode: false })
      if (this.#ends.has(signIn.id)) continue
      this.#ends.add(signIn.id)
      setTimeout(() => this.send('continueAgentSignIn', { signIn: signIn.id, step: { kind: 'code', code: 'approved' }, idempotencyKey: signIn.id }), approves)
    }
  }
  readonly #ends = new Set<string>()

  #payers(agent: string) {
    const allowed = (this.world.rest?.agents as { agentSubscriptions?: boolean } | undefined)?.agentSubscriptions !== false
    const signedIn = allowed && this.#agents.find((one) => one.agent === agent)?.accounts?.some(({ state }) => state === 'signedIn')
    return [NEXUS, ...(signedIn ? [plan(agent)] : [])]
  }
  #usual(agent: string) {
    const { agents = [] } = (this.world.rest?.agents ?? {}) as { agents?: { agent: string; route: string }[] }
    const wants = agents.find((one) => one.agent === agent)?.route === 'subscription' ? plan(agent) : NEXUS
    return this.#payers(agent).includes(wants) ? wants : NEXUS
  }

  /** Whether the person said who pays for it. A world that does not tell stands for one who did. */
  #picked(agent: string) {
    const { agents = [] } = (this.world.rest?.agents ?? {}) as { agents?: { agent: string; from?: string }[] }
    return agents.find((one) => one.agent === agent)?.from !== 'default'
  }

  /** The call as the engine's fake takes it, or the refusal of a real engine. */
  asked(frame: Frame): Frame | { error: object } {
    // Gateway passes these on to the machine's engine, which has only its own agents. So has the engine's fake.
    if (frame.args && 'machine' in frame.args && ['watchAgents', 'checkAgents', 'signInAgent', 'continueAgentSignIn', 'changeAgent'].includes(frame.call ?? '')) {
      const { machine: _, ...args } = frame.args
      return this.asked({ ...frame, args })
    }
    if (frame.call === 'signInAgent' && this.world.approves) {
      const { mode, ...rest } = frame.args ?? {}
      this.#byCode = mode === 'deviceCode' ? String(rest.agent) : undefined
      return { ...frame, args: rest }
    }
    if (this.world.personOnly?.includes(String(frame.args?.session)) && STEERS.includes(frame.call ?? '')) return { error: { type: 'permission_error', code: 'plan_login_person_only', message: 'only its person steers a session on a stored login' } }
    const goes = String(frame.args?.session)
    if (frame.call === 'sendSessionMessage' && this.#leaves.has(goes)) {
      this.#sessions.set(goes, { ...this.#sessions.get(goes), account: this.#leaves.get(goes) })
      this.#leaves.delete(goes)
    }
    const { provider, account, ...args } = frame.args ?? {}
    if (frame.call === 'configureSession' && account != null && !args.agent) {
      // Codex keeps the account that it began with.
      const row = this.world.local?.sessions?.find(({ row }) => row.id === args.session)?.row
      if (row?.agent === 'codex') return refused('account', 'This agent uses one account for the whole session.')
      this.#sessions.set(String(args.session), { ...this.#sessions.get(String(args.session)), account: String(account) })
      return { ...frame, args }
    }
    // The person's press: the organization's own key pays until the plan resets, or the plan again.
    if (frame.call === 'configureSession' && args.via && !args.agent) {
      const { via, ...rest } = args
      const id = String(args.session)
      const row = this.world.local?.sessions?.find(({ row }) => row.id === id)?.row
      const limits = row?.limited
      const until = limits?.resetsAt ?? new Date(Date.now() + 5 * 3_600_000).toISOString()
      const name = row?.agent === 'codex' ? 'ChatGPT' : 'Claude'
      if (via === 'planCredits') this.#sessions.set(id, { planCreditsUntil: until })
      else if (via === 'nexusAgent') this.#sessions.set(id, { provider: NEXUS, planPaysFrom: until, planAgent: String(row?.agent) })
      else this.#sessions.set(id, via === 'nexus' ? { provider: NEXUS, planPaysFrom: until } : { provider: plan(String(row?.agent)), account: '', planPaysFrom: undefined })
      if (via !== 'subscription' && limits) {
        this.#went.add(id)
        void this.notice(id, `${via === 'nexus' ? "Your organization's key pays" : via === 'nexusAgent' ? 'Nexus goes on with this on credits' : `Your ${name} usage credits pay`} until your ${name} plan resets today at 3:40 PM.`).then(() => this.send('sendSessionMessage', { session: id, text: 'Continue where you left off.', idempotencyKey: `press:${id}` }))
      }
      return { ...frame, args: rest }
    }
    // Its one list of payers has no plan: the account that a start names is checked and told of here.
    const { planAccount, ...rest } = args
    if ((frame.call === 'resolveSessionStart' || frame.call === 'createSession') && planAccount != null) {
      const one = this.#agents.find((agent) => agent.agent === args.agent)?.accounts?.find(({ id }) => id === planAccount)
      if (one?.state !== 'signedIn' || (provider && provider !== plan(String(args.agent))) || (frame.call === 'createSession' && this.world.accountGoes)) return refusedStart('That Claude Code account is signed out. Sign it in again, then start the session.')
      return { ...frame, args: rest }
    }
    return provider === undefined ? frame : { ...frame, args }
  }

  /** What the server sends, with who pays on it. `args`: of the call that it answers. */
  onto<F extends Frame>(frame: F, call?: string, args: Record<string, unknown> = {}): F {
    if (frame.event === 'agentsChanged') this.#approved((this.#agents = (frame.payload as { agents: AgentStatus[] }).agents) as AgentStatus[])
    if ((call === 'resolveSessionStart' || call === 'createSession') && frame.ok) {
      const { start, choices } = frame.ok as Answer
      const agent = start.agent.value
      if (args.provider && !this.#payers(agent).includes(String(args.provider))) return { ...frame, ok: undefined, ...refused('provider', `${String(args.provider)} cannot pay for this session.`) }
      const named = args.planAccount as string | undefined
      const asked = (args.provider as string | undefined) ?? (named === undefined ? undefined : plan(agent))
      start.provider = { value: asked ?? this.#usual(agent), from: asked ? 'asked' : this.#picked(agent) ? 'person' : 'default' }
      const starts = named ?? this.#agents.find((one) => one.agent === agent)?.accounts?.find(({ starts }) => starts)?.id
      if (start.planAccount) start.planAccount = { value: start.provider.value === NEXUS ? null : (starts ?? null), from: named === undefined ? 'default' : 'asked' }
      if (choices) choices.provider = this.#payers(agent).map((value) => ({ value, name: value === NEXUS ? 'Nexus' : 'Your plan' }))
      const { row } = frame.ok as { row?: { id: string } }
      if (row) this.#sessions.set(row.id, { provider: start.provider.value!, account: starts })
    }
    if (this.#sessions.size || this.world.local?.sessions?.some(({ row }) => row.background)) this.#mark(frame)
    return frame
  }

  /** Every session's row in what is sent. */
  #mark(value: unknown) {
    if (!value || typeof value !== 'object') return
    const row = value as { id?: string; title?: string; details?: object }
    const pays = row.title !== undefined && row.id ? this.#sessions.get(row.id) : undefined
    if (pays) row.details = { ...row.details, ...pays }
    if (pays?.planAgent) Object.assign(row, { agent: 'nexus', model: 'anthropic/claude-opus-5.6' })
    if (row.title !== undefined && row.id && this.#went.has(row.id)) delete (row as { limited?: unknown }).limited
    // The engine's fake knows no background work.
    const background = row.title !== undefined && this.world.local?.sessions?.find((one) => one.row.id === row.id)?.row.background
    if (background) Object.assign(row, { background })
    for (const one of Object.values(value)) this.#mark(one)
  }
}
