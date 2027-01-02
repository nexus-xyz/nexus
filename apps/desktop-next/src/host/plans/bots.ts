import { randomUUID } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import type { PlanApproval } from '@shared/contract'
import { type Gateway, GatewayError } from '@shared/gateway'
import type { AgentAccount, AgentStatus } from '@shared/nexus-kit/protocol/types'
import { list, obj, seg, str } from '@shared/rest/read'
import { log } from '../log'
import { configDir } from '../paths'
import { type Kept, readKept } from './kept'
import type { SignIns } from './signIns'

// A personal bot on its owner's Claude plan. Nexus's server has no login for it, so a run waits in the server's queue
// until an app of the owner asks for it (`POST /v1/bots/plan/claim`). The server then starts the run's machine, and this
// app gives that machine the login, as it does for a session (./machine.ts).
//
// Before an owner's first ask the server lets the budget pay for such a bot, and never again after it. So this app asks
// only once the person chose the plan for a bot here, or when a run says already that it waits for their computer.

/** The server takes a computer for closed after 90 seconds. */
const EVERY_MS = 30_000
/** A server that has no such call, or starts no runs, is left alone for so long. Also: how often it looks for a run that waits. */
const REST_MS = 10 * 60_000
/** To read an agent the engine starts it. */
const LIMITS_MS = 15 * 60_000
/** The most runs that one look starts. */
const MOST = 4
/** A machine that has no login by then failed its run. */
const YOUNG_MS = 10 * 60_000
const TRIES = 5
/** How many runs' sessions are remembered: a machine that wakes gets the login again, in the way of a bot's. */
const CLAIMS = 200
const AGENT = 'claude-code'

interface Where {
  gateway: Gateway
  org: string
  approvals: readonly PlanApproval[]
  kept: Kept
  /** True while the same person is in the same organization. */
  here(): boolean
}
export interface ForBots {
  /** Undefined: nobody is here, or this server takes no login for a bot. */
  where(): Promise<Where | undefined>
  agents(): Promise<readonly AgentStatus[] | undefined>
  change(work: (kept: Kept) => Kept): Promise<void>
  /** The session runs on this plan: its machine gets it. */
  runs(session: string, approval: string): Promise<void>
  again(session: string): Promise<void>
  failed(session: string): boolean
}
interface Claim {
  body: object
  key: string
  approval: string
  org: string
  gateway: Gateway
  tries: number
}

export class BotRuns {
  #timer: ReturnType<typeof setInterval> | undefined
  #running: Promise<void> | undefined
  /** One that got no answer. The same key again: a run that the server started for it is told, and no second one starts. */
  #open: Claim | undefined
  #rests: { gateway?: Gateway; until: number } = { until: 0 }
  /** The person's bots that are on their plan, as the server at `#at` said last. */
  #mine: string[] = []
  #at: Gateway | undefined
  #looked = 0
  #broke = false
  /** The last read of the sign-ins failed: the log said so once. */
  #signInsBroke = false
  #limits: { at: number; claude?: AgentStatus } = { at: 0 }

  constructor(
    private readonly plans: ForBots,
    private readonly signIns?: SignIns,
  ) {}

  /** At the start of the app: also a machine that was coming up when it closed gets its login. */
  begin() {
    clearInterval(this.#timer)
    this.#timer = setInterval(() => void this.look(), EVERY_MS)
    this.#timer.unref()
    void this.look()
  }

  async start(chosen: boolean): Promise<void> {
    if (chosen) {
      const where = await this.plans.where()
      if (where) await this.#starts(where)
    }
    // The one under way may have asked before this.
    await this.#running
    this.#looked = 0
    await this.look()
  }
  #starts = ({ org, here }: Where) => this.plans.change((kept) => (here() && !kept.bots.includes(org) ? { ...kept, bots: [...kept.bots, org] } : kept))

  look(): Promise<void> {
    return (this.#running ??= this.#look()
      .then(() => void (this.#broke = false))
      // Out of reach, or refused: the next look asks again.
      .catch((error: unknown) => {
        if (!this.#broke) log('warn', `the bots' runs could not be asked for${error instanceof GatewayError ? `: ${error.code ?? error.status}` : ''}`)
        this.#broke = true
      })
      .finally(() => (this.#running = undefined)))
  }

  async #look() {
    const where = await this.plans.where()
    if (!where) return
    const { gateway, org, kept, here } = where
    for (const [session, at] of Object.entries(kept.claims)) if (Date.now() - at < YOUNG_MS && (!this.#seen.has(session) || this.plans.failed(session))) await this.#give(session)
    // A bot's conversation and its plan workers wait for this computer's login (./signIns.ts), whether or not a run waits.
    // A read of them that fails does not keep the runs that wait below from their claim.
    if (where.approvals.length && here()) await this.#signInsLook(gateway)
    if (this.#rests.gateway === gateway && Date.now() < this.#rests.until) return
    const chosen = kept.bots.includes(org)
    if (this.#at !== gateway) [this.#at, this.#looked, this.#mine] = [gateway, 0, []]
    if (!chosen && !where.approvals.length) return
    if (Date.now() - this.#looked >= REST_MS) {
      this.#mine = await onPlan(gateway)
      if (!chosen && (await waits(gateway, this.#mine)) && here()) await this.#starts(where)
      this.#looked = Date.now()
    }
    if (!this.#mine.length || !here() || !readKept().bots.includes(org)) return
    for (let started = 0; started < MOST && here(); started++) if (!(await this.#claim(where))) return
  }
  async #signInsLook(gateway: Gateway) {
    try {
      await this.signIns?.look(gateway)
      this.#signInsBroke = false
    } catch (error) {
      // Out of reach, or refused: the next look reads them again.
      if (!this.#signInsBroke) log('warn', `the bots' sign-ins could not be read${error instanceof GatewayError ? `: ${error.code ?? error.status}` : ''}`)
      this.#signInsBroke = true
    }
  }
  /** The sessions whose machine this app is giving the login since it opened. */
  readonly #seen = new Set<string>()
  #give(session: string) {
    this.#seen.add(session)
    return this.plans.again(session)
  }

  /** False: nothing more waits now. */
  async #claim({ gateway, org, approvals, here }: Where): Promise<boolean> {
    if (this.#open && (this.#open.gateway !== gateway || this.#open.org !== org)) this.#open = undefined
    if (!this.#open) {
      if (approvals.length && Date.now() - this.#limits.at > LIMITS_MS) this.#limits = { at: Date.now(), claude: (await this.plans.agents().catch(() => undefined))?.find(({ agent }) => agent === 'claude') }
      if (!here()) return false
      const { approval, until } = accountFor(approvals, this.#limits.claude, Date.now())
      const body = { computerId: computerId(), agents: approval ? [AGENT] : [], ...(until && { usedUpUntilMs: until }) }
      this.#open = { body, key: randomUUID(), approval: approval?.id ?? '', org, gateway, tries: 0 }
    }
    this.#open.tries++
    const { body, key, approval } = this.#open
    let answer: Record<string, unknown>
    try {
      answer = obj(await gateway.post('/v1/bots/plan/claim', body, { 'Idempotency-Key': key }))
    } catch (error) {
      const { status, code } = error instanceof GatewayError ? error : { status: 0, code: null }
      const off = status === 404 || code === 'bot_runs_off'
      if (off) this.#rests = { gateway, until: Date.now() + REST_MS }
      if (off || (status >= 400 && status < 500 && code !== 'idempotency_in_progress') || this.#open.tries >= TRIES) this.#open = undefined
      if (off) return false
      throw error
    }
    this.#open = undefined
    const session = str(answer.sessionId)
    if (!session || !here()) return false
    this.#seen.add(session)
    await this.plans.change((kept) => ({ ...kept, claims: Object.fromEntries([...Object.entries(kept.claims).slice(1 - CLAIMS), [session, Date.now()]]) }))
    await this.plans.runs(session, approval)
    return true
  }
}

/** What the server knows this computer by. It says nothing about it, and stays over a sign-out. */
export function computerId(): string {
  const file = join(configDir(), 'computer-id')
  try {
    const known = readFileSync(file, 'utf8').trim()
    if (known) return known
  } catch {
    // Not yet.
  }
  const id = randomUUID()
  mkdirSync(configDir(), { recursive: true, mode: 0o700 })
  writeFileSync(file, id, { mode: 0o600 })
  return id
}

/** Only Claude runs need this computer. Gateway holds the ChatGPT login. */
const onPlan = async (gateway: Gateway) => list(await gateway.get('/v1/bots'), 'bots').flatMap((bot) => ((bot.agent === AGENT || bot.agent === 'claude') && bot.ownerKind === 'person' && bot.pays === 'plan' && bot.runsOn === 'cloud' ? [str(bot.id)] : []))

/** Whether a run of the person's own bots says that it waits for their computer or their plan. The budget pays for none of those any more. */
async function waits(gateway: Gateway, mine: readonly string[]): Promise<boolean> {
  for (const id of mine) {
    const runs = list(await gateway.get(`/v1/bots/${seg(id)}/runs?limit=5`), 'runs')
    if (runs.some((run) => run.status === 'queued' && ['waiting_for_computer', 'no_plan', 'plan_used_up'].includes(str(obj(run.reason).code)))) return true
  }
  return false
}

/** Until when nothing is left of the account. Undefined: something is, or nobody says. */
function usedUp({ limits = [] }: AgentAccount, now: number): number | undefined {
  const ends = limits.flatMap(({ usedPercent, models, resetsAt }) => (usedPercent >= 100 && !models?.length && resetsAt && Date.parse(resetsAt) > now ? [Date.parse(resetsAt)] : []))
  return ends.length ? Math.max(...ends) : undefined
}

/** The account that a bot's next run takes: the one that new sessions start on. Where sessions switch accounts near a
 *  limit, another one while that has nothing left. `until`: nothing is left before then. */
export function accountFor(approvals: readonly PlanApproval[], claude: AgentStatus | undefined, now: number): { approval?: PlanApproval; until?: number } {
  const all = approvals.map((approval) => {
    const account = claude?.accounts?.find(({ id, email }) => (approval.email && email ? approval.email.toLowerCase() === email.toLowerCase() : id === approval.account))
    return { approval, account, until: account && usedUp(account, now) }
  })
  const usual = all.find(({ account }) => account?.starts) ?? all.find(({ approval }) => approval.account === '') ?? all[0]
  if (!usual?.until || !claude?.switchesAccounts) return { approval: usual?.approval, until: usual?.until }
  const others = all.filter((one) => one === usual || !one.account?.skipped).sort((a, b) => (a.until ?? 0) - (b.until ?? 0))
  return { approval: others[0]!.approval, until: others[0]!.until }
}
