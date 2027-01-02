import { createHash } from 'node:crypto'
import type { AgentStatus } from '@shared/nexus-kit/protocol/types'
import type { Approving, PlanApproval, PlanDelivery, PlanOffer, PlansView } from '@shared/contract'
import { type Gateway, GatewayError } from '@shared/gateway'
import { ALLOW_FIRST, endOnMachines, keepsLogins, readLogins, refusalOf, removeLogin, SIGN_IN_AGAIN } from '@shared/planLogins'
import type { Auth } from '../auth'
import { log, toMain } from '../log'
import { type Approval, approve, claudeProgram, type Ended } from './approval'
import { accountFor, BotRuns } from './bots'
import { SignIns } from './signIns'
import { dropKept, type Kept, nothingKept, readKept, writeKept } from './kept'
import { keychain, type Keychain, NoKeychain } from './keychain'
import { giveClaude } from './machine'
import { endAttempt, readAttempt, startChatgpt } from '@shared/planConnect'
import { Deliveries } from '@shared/planDeliveries'
import { giveSealed, machineUp } from '@shared/planMachine'
import { PlanToken, withoutTokens } from '@shared/planToken'

// The plan accounts that the person connected, for their cloud machines too. Claude's token is in this computer's
// keychain and nowhere else: this app gives it to the machine of each session on that plan. ChatGPT's login is with the
// server, and on a server from before that each machine asks for a code. ./README.md says who holds a token and where it goes.

interface Asked {
  agent: string
  account: string
  email?: string
  plan?: string
  renews?: boolean
  /** The sign-in that it follows by itself. */
  after?: string
}
interface Run {
  asked: Asked
  view: Approving
  stop(): void
}
/** What a test gives in place of the keychain and of Claude. */
export interface Tools {
  keys: Keychain
  program(): Promise<string | undefined>
  approve: typeof approve
  /** Between two looks at a ChatGPT sign-in. */
  every: number
  give: typeof giveClaude
  /** The agents of this computer: which account new sessions start on, and what is left of each. */
  agents(): Promise<readonly AgentStatus[] | undefined>
}

const CLAUDE = 'claude'
const CODEX = 'codex'
/** What the server said is taken as it is for so long. */
const FRESH_MS = 20_000
/** So many sessions are remembered. */
const SESSIONS = 200

const WHY: Record<Exclude<Ended['kind'], 'approved' | 'failed' | 'cancelled'>, string> = {
  declined: 'You declined it in the browser.',
  late: 'Nobody approved it in time.',
  'no-claude': "Claude Code isn't installed on this computer. Install it, then try again.",
  'no-terminal': "Nexus can't open the Claude approval on this computer. Run this in a terminal and copy the token it prints.",
}
const NOT_COPIED = "That isn't a token from “claude setup-token”. Copy the whole token, then try again."
const NOT_ALLOWED = "Your organization doesn't allow personal plans."

export class Plans {
  readonly #tools: Tools
  readonly #runs = new Map<string, Run>()
  readonly #machines = new Deliveries(() => this.#emit())
  /** The person's bots that run on their Claude plan. */
  readonly bots = new BotRuns({
    where: () => this.#forBots(),
    agents: () => this.#tools.agents(),
    change: (work) => this.#inTurn(async () => {
      const kept = readKept()
      if (kept.owner === this.#owner()) writeKept(work(kept))
    }),
    runs: (session, approval) => this.runs(session, approval),
    again: (session) => this.give(session, this.#machines.all[session]?.state !== 'failed'),
    failed: (session) => this.#machines.all[session]?.state === 'failed',
  }, new SignIns({
    account: () => accountFor(this.#shown.filter(({ agent, kept }) => agent === CLAUDE && kept === 'computer'), undefined, Date.now()).approval?.id,
    give: async (machine, account) => {
      if (!this.#botsCould() || this.#barred(CLAUDE)) return 'plans-off'
      const token = await this.#tools.keys.get(account)
      if (!token) return 'no-token'
      return (await this.#tools.give(this.auth.gateway, machine, token)) ? 'given' : 'not-kept'
    },
  }))
  #count = 0
  /** The sign-ins that an approval followed: a second window tells of the same one. */
  readonly #followed = new Set<string>()
  #shown: PlanApproval[] = []
  #offers: Record<string, PlanOffer> = {}
  #reading = false
  #unread = false
  #signInAgain = false
  #confirm?: string
  /** Whom and when the server was asked last. */
  #read: { gateway?: Gateway; at: number } = { at: 0 }
  /** One change at a time: two would each write the list that they read. */
  #last: Promise<unknown> = Promise.resolve()

  constructor(
    private readonly auth: Pick<Auth, 'account' | 'gateway'>,
    private readonly tell: (view: PlansView) => void,
    tools: Partial<Tools> = {},
  ) {
    this.#tools = { keys: keychain(), program: async () => process.env.NEXUS_ELECTRON_CLAUDE ?? claudeProgram(), approve, every: 3_000, give: giveClaude, agents: async () => undefined, ...tools }
  }

  /** Whose the plans are now. Undefined: nobody is here, or it is not known who. */
  #owner(): string | undefined {
    const { account } = this.auth
    return account?.user ? createHash('sha256').update(`${account.gateway}|${account.user}`).digest('hex') : undefined
  }
  #org = () => this.auth.account?.org ?? undefined
  /** True while the same person is in the same organization. */
  #here() {
    const [owner, org] = [this.#owner(), this.#org()]
    return () => this.#owner() === owner && this.#org() === org
  }

  get view(): PlansView {
    return { approvals: this.#shown, approving: [...this.#runs.values()].map(({ view }) => view), offers: this.#offers, ...(this.#reading && { reading: true }), ...(this.#unread && { unread: true }), ...(this.#signInAgain && { signInAgain: true }), ...(this.#confirm && { confirm: this.#confirm }), ...(this.#startsBots() && { bots: true }), ...(Object.keys(this.#machines.all).length > 0 && { machines: this.#machines.all }) }
  }
  #emit() {
    this.tell(this.view)
  }

  #inTurn<T>(work: () => Promise<T>): Promise<T> {
    const done = this.#last.then(work, work)
    this.#last = done.catch(() => {})
    return done
  }

  /** The state for a window that just opened. It does not wait for the server. */
  async look(): Promise<PlansView> {
    await this.#own()
    void this.#ask()
    return this.view
  }
  /** The person comes back from the page where they allow this device, or a start was refused for it. */
  async readAgain(): Promise<PlansView> {
    this.#read.at = 0
    await this.#ask()
    return this.view
  }
  /** The person or their organization changed. */
  async settle(): Promise<void> {
    await this.#own()
    await this.#ask()
  }

  /** What is kept for the person of now. What another person left is deleted; what somebody without an account
   *  connected goes with them into their new account. */
  #own(): Promise<void> {
    return this.#inTurn(async () => {
      const owner = this.#owner()
      let kept = readKept()
      if (owner && kept.owner !== owner && kept.approvals.length + kept.logins.length) {
        await this.#empty(kept)
        kept = nothingKept(owner)
        writeKept(kept)
      }
      if (!owner || !this.auth.account) [this.#offers, this.#unread, this.#signInAgain, this.#confirm] = [{}, false, false, undefined]
      // Another organization has its own answer.
      else if (this.#read.gateway && this.#read.gateway !== this.auth.gateway) [this.#offers, this.#confirm] = [{}, undefined]
      await this.#show(kept)
    })
  }

  async #show(kept: Kept) {
    const owner = this.#owner()
    if (!owner || (kept.owner !== owner && kept.approvals.length + kept.logins.length)) this.#shown = []
    else {
      const here = await Promise.all(kept.approvals.map(async (one) => (one.kept === 'nowhere' || (await this.#tools.keys.get(one.id))) && one))
      const there = this.auth.account && kept.org === this.#org() ? kept.logins.map((one) => ({ ...one, account: kept.accounts[one.id] })) : []
      this.#reading = !!this.auth.account && this.#read.gateway !== this.auth.gateway
      this.#shown = [...there, ...here.filter((one) => !!one)]
    }
    this.#emit()
  }

  /** What the server keeps for the person. */
  #ask(): Promise<void> {
    return this.#inTurn(async () => {
      const { account, gateway } = this.auth
      if (!account || !this.#owner() || (this.#read.gateway === gateway && Date.now() - this.#read.at < FRESH_MS)) return
      const here = this.#here()
      const answer = await readLogins(gateway, 0, true).catch(() => undefined)
      if (!here()) return
      this.#read = { gateway, at: Date.now() }
      this.#reading = false
      // Out of reach: what it said last stays.
      this.#unread = !answer
      this.#signInAgain = !!answer?.signInAgain
      if (answer?.signInAgain) {
        // What is connected is not known, so nothing of it is forgotten.
        this.#offers = {}
        return this.#emit()
      }
      if (!answer) {
        // The next look asks again.
        this.#read.at = 0
        return this.#emit()
      }
      this.#offers = answer.offers
      this.#confirm = answer.confirm
      const kept: Kept = { ...readKept(), owner: this.#owner()!, logins: answer.logins, org: this.#org() }
      kept.accounts = Object.fromEntries(Object.entries(kept.accounts).filter(([id]) => answer.logins.some((one) => one.id === id)))
      writeKept(kept)
      await this.#show(kept)
    })
  }

  async #empty(kept: Kept) {
    this.#machines.clear()
    for (const { id } of kept.approvals) await this.#tools.keys.delete(id)
    dropKept()
  }

  /** The person signs out: what this computer keeps goes first. What the server keeps is theirs on every device. */
  signedOut(): Promise<void> {
    for (const agent of [...this.#runs.keys()]) this.cancel(agent)
    return this.#inTurn(async () => {
      await this.#empty(readKept())
      this.#shown = []
      this.#emit()
    })
  }

  forget(id: string): Promise<void> {
    return this.#inTurn(async () => {
      const kept = readKept()
      if (kept.logins.some((one) => one.id === id)) {
        await removeLogin(this.auth.gateway, id).catch((error: unknown) => {
          // Another device was first.
          if (!(error instanceof GatewayError && error.status === 404)) throw error
        })
      } else if (kept.approvals.some((one) => one.id === id)) {
        // The token first: a machine that asks again gets none. A server that does not answer leaves the plan here, to
        // disconnect once more.
        await this.#tools.keys.delete(id)
        if (kept.approvals.some((one) => one.id === id && one.agent === CLAUDE)) await endOnMachines(this.auth.gateway)
      } else return
      const next = { ...kept, approvals: kept.approvals.filter((one) => one.id !== id), logins: kept.logins.filter((one) => one.id !== id) }
      writeKept(next)
      await this.#show(next)
    })
  }

  /** Starts the approval in the person's browser. The state says how it goes. A new one takes the place of the last. */
  async approve(asked: Asked): Promise<void> {
    const { agent, after } = asked
    if (after && this.#followed.has(after)) return
    if (after) this.#followed.add(after)
    this.#runs.get(agent)?.stop()
    if (!this.#owner()) throw new Error('Sign in to Nexus to use your plan in the cloud.')
    if (this.#signInAgain) throw new Error(SIGN_IN_AGAIN)
    const no = this.#barred(agent)
    if (no) throw new Error(no)
    // Said before the approval: the server would refuse what comes of it.
    if (this.#confirm) throw new Error(ALLOW_FIRST)
    const run: Run = { asked, view: { id: `cloud:${Date.now()}:${++this.#count}`, agent, account: asked.account, state: 'starting' }, stop() {} }
    this.#runs.set(agent, run)
    this.#emit()
    if (agent === CLAUDE) return this.#claude(run)
    if (agent === CODEX && keepsLogins(this.#offers[CODEX])) return void this.#chatgpt(run)
    // Its login never leaves this computer, so there is nothing to approve: each machine asks for a code.
    await this.#finish(run, () => this.#add(asked, 'nowhere'))
  }
  /** Why the server lets no cloud session run on this agent's plan now. */
  #barred(agent: string): string | undefined {
    const offer = this.#offers[agent]
    return offer === 'organization' ? NOT_ALLOWED : offer === 'off' ? `${agent === CODEX ? 'ChatGPT' : 'Claude'} plans aren't available in the cloud right now.` : undefined
  }
  #now = (run: Run) => this.#runs.get(run.asked.agent) === run
  #set(run: Run, change: Partial<Approving>) {
    if (!this.#now(run)) return
    run.view = { ...run.view, ...change }
    this.#emit()
  }
  #over(run: Run) {
    if (!this.#now(run)) return
    this.#runs.delete(run.asked.agent)
    this.#emit()
  }

  async #claude(run: Run) {
    const here = this.#here()
    const program = await this.#tools.program()
    if (!this.#now(run)) return
    if (!program) return this.#ended(run, here, { kind: 'no-claude' })
    const running: Approval = this.#tools.approve(program, (link) => this.#set(run, { state: 'waiting', link }))
    run.stop = () => running.cancel()
    void running.ended.then(
      (how) => this.#ended(run, here, how),
      // Its words are not shown: nobody knows what is in them.
      () => this.#ended(run, here, { kind: 'failed', why: '' }),
    )
  }

  async #ended(run: Run, here: () => boolean, how: Ended): Promise<void> {
    if (!this.#now(run)) return
    if (how.kind === 'cancelled') return this.#over(run)
    if (how.kind === 'approved') return this.#keep(run, here, how.token)
    log('info', `the approval of a Claude plan ended: ${how.kind}`)
    const why = how.kind === 'failed' ? (how.why ? `Claude Code ended without an approval: ${how.why}` : 'Claude Code ended without an approval. Check that it is up to date, then try again.') : WHY[how.kind]
    this.#set(run, { state: 'failed', link: undefined, why, ...(how.kind === 'late' && { late: true }), ...(how.kind === 'no-terminal' && { byCopy: true }) })
  }

  #keep = (run: Run, here: () => boolean, token: PlanToken) =>
    this.#finish(run, async () => {
      // Somebody else is here now, or the person stopped it: this approval is nobody's.
      if (!here() || !this.#now(run)) return
      await this.#add(run.asked, 'computer', token)
    })

  /** `work` in its turn, and the run is over. What went wrong shows in it. */
  async #finish(run: Run, work: () => Promise<unknown>) {
    try {
      await this.#inTurn(work)
      this.#over(run)
    } catch (error) {
      const said = refusalOf(error, run.asked.agent) ?? (error instanceof NoKeychain || error instanceof GatewayError ? withoutTokens(error.message) : "Couldn't save the approval. Try again.")
      this.#set(run, { state: 'failed', link: undefined, code: undefined, why: said })
    }
  }

  async #add(asked: Asked, where: 'computer' | 'nowhere', token?: PlanToken) {
    const owner = this.#owner()
    if (!owner) return
    const kept = readKept()
    const mine = kept.owner === owner ? kept : nothingKept(owner)
    const slot = same(mine.approvals, asked)
    const one: PlanApproval = { id: slot?.id ?? newId(mine.approvals), agent: asked.agent, account: asked.account, email: asked.email, plan: asked.plan, kept: where }
    if (token) await this.#tools.keys.set(one.id, token)
    const next = { ...mine, approvals: slot ? mine.approvals.map((each) => (each === slot ? one : each)) : [...mine.approvals, one] }
    writeKept(next)
    await this.#show(next)
  }

  /** A sign-in at the server: this computer never holds that login. */
  async #chatgpt(run: Run) {
    const { gateway } = this.auth
    const here = this.#here()
    let id = ''
    run.stop = () => void (id && endAttempt(gateway, id).catch(() => {}))
    try {
      let now = await startChatgpt(gateway, loginFor(readKept(), run.asked)?.id)
      id = now.id
      // Stopped while the server answered.
      if (!this.#now(run)) return run.stop()
      if (now.state === 'waiting' && now.link) {
        this.#set(run, { state: 'waiting', link: now.link, code: now.code, codeEndsAt: now.endsAt })
        if (!run.asked.renews) toMain({ kind: 'open-external', url: now.link })
      }
      while (now.state === 'waiting') {
        await new Promise((resolve) => setTimeout(resolve, this.#tools.every))
        if (!this.#now(run) || !here()) return this.#over(run)
        if (now.endsAt && Date.parse(now.endsAt) < Date.now()) now = { ...now, state: 'expired' }
        else
          now = await readAttempt(gateway, id).catch((error: unknown) => {
            // A dropped connection does not end what the person approves right now.
            if (error instanceof GatewayError && (error.status === 0 || error.status >= 500)) return now
            throw error
          })
      }
      // On another device, or by a newer one of this person's.
      if (now.state === 'cancelled') return this.#over(run)
      if (now.state !== 'connected') return this.#set(run, { state: 'failed', link: undefined, code: undefined, late: now.state === 'expired', why: now.state === 'expired' ? 'The code expired.' : now.why || 'ChatGPT did not connect. Try again.' })
      this.#read.at = 0
      await this.#ask()
      this.#over(run)
    } catch (error) {
      this.#set(run, { state: 'failed', link: undefined, code: undefined, why: refusalOf(error, CODEX) ?? (error instanceof GatewayError ? error.message : 'ChatGPT did not connect. Try again.') })
    }
  }

  /** A new cloud session runs on a plan that only this computer can give. */
  async runs(session: string, approval: string): Promise<void> {
    await this.#inTurn(async () => {
      const kept = readKept()
      if (kept.owner !== this.#owner() || !kept.approvals.some(({ id }) => id === approval)) throw new Error("That plan is no longer connected.")
      writeKept({ ...kept, sessions: Object.fromEntries([...Object.entries(kept.sessions).slice(1 - SESSIONS), [session, approval]]) })
    })
    await this.give(session)
  }

  /** A bot's machine gets the login in the older way (./machine.ts), also where the person's own sessions get it sealed: the
   *  sealed one is for those only. A server that wants a new sign-in for the plans still starts the bots' runs. */
  #botsCould = () => !!this.auth.account && !!this.#owner() && !this.#unread && this.#read.gateway === this.auth.gateway && !this.#barred(CLAUDE)
  #startsBots = () => this.#botsCould() && this.#shown.some(({ agent, kept }) => agent === CLAUDE && kept === 'computer')
  async #forBots() {
    if (!this.auth.account || !this.#owner()) return undefined
    // Most people: nothing to ask the server for.
    const { bots, approvals: all } = readKept()
    if (!bots.length && !all.some(({ agent }) => agent === CLAUDE)) return undefined
    if (this.#unread || this.#read.gateway !== this.auth.gateway) await this.#ask()
    const kept = readKept()
    if (!this.#botsCould() || kept.owner !== this.#owner()) return undefined
    const approvals = this.#shown.filter((one) => one.agent === CLAUDE && one.kept === 'computer')
    return { gateway: this.auth.gateway, org: this.#org() ?? '', approvals, kept, here: this.#here() }
  }

  /** Gives the session's machine its plan, once it is up. It answers at once: the view says how it goes. */
  async give(session: string, woke = false): Promise<void> {
    if (!this.auth.account || !this.#owner()) return
    // Which of the two ways: a server that did not answer yet gets no token in the older one.
    if (this.#unread || this.#read.gateway !== this.auth.gateway) await this.#ask()
    const { owner, sessions, approvals, claims } = readKept()
    const ofBot = session in claims
    if (this.#unread || (this.#signInAgain && !ofBot) || this.#read.gateway !== this.auth.gateway || !this.auth.account) return
    const mine = owner === this.#owner() ? approvals : []
    const here = this.#here()
    const every = this.#tools.every
    const gateway = () => this.auth.gateway
    const whyOf = (error: unknown) => {
      log('warn', 'a plan did not reach its cloud machine')
      return error instanceof GatewayError || error instanceof NoKeychain ? withoutTokens(error.message) : undefined
    }
    const named = mine.find(({ id }) => id === sessions[session])
    if (this.#offers[CLAUDE] === 'on' && named?.agent !== CODEX && !ofBot) {
      // The server knows which sessions run on the person's Claude plan, also those of their other devices. With two
      // accounts here, one of those is not given a guess.
      const claude = mine.filter(({ agent, kept }) => agent === CLAUDE && kept === 'computer')
      const one = named ?? (claude.length === 1 ? claude[0] : undefined)
      return this.#machines.start(session, CLAUDE, true, (goesOn) => giveSealed(gateway, session, async () => one && this.#tools.keys.get(one.id), () => here() && goesOn(), every, woke), whyOf)
    }
    const now = this.#machines.all[session]
    if (!named || (now && now.state !== 'failed' && !woke)) return
    this.#machines.start(session, named.agent, false, (goesOn) => this.#deliver(session, named, ofBot, () => here() && goesOn()), whyOf)
  }
  /** On a server from before plan logins, and for a bot's run. Undefined: there is nothing to say of it. */
  async #deliver(session: string, { id, agent }: PlanApproval, ofBot: boolean, goesOn: () => boolean): Promise<PlanDelivery | undefined> {
    const machine = await machineUp(() => this.auth.gateway, session, goesOn, this.#tools.every)
    if (!machine) return undefined
    const no = this.#barred(agent)
    if (no) return { state: 'failed', agent, why: no }
    if (agent !== CLAUDE) return { state: 'code', agent, machine: machine.id }
    // The person's own sessions get it sealed, on every other server.
    if (this.#offers[CLAUDE] && !ofBot) return undefined
    const token = await this.#tools.keys.get(id)
    if (!token || !goesOn()) return undefined
    if (!(await this.#tools.give(this.auth.gateway, machine.id, token))) return { state: 'failed', agent }
    return { state: 'given', agent, machine: machine.id }
  }

  cancel(agent: string) {
    const run = this.#runs.get(agent)
    if (!run) return
    run.stop()
    this.#over(run)
  }

  /** The window says that the person copied the token. Main reads it, so the window never does. */
  takeCopied() {
    if (this.#runs.get(CLAUDE)?.view.byCopy) toMain({ kind: 'read-copied-token' })
  }
  async copied(text: string | null): Promise<void> {
    const run = this.#runs.get(CLAUDE)
    if (!run?.view.byCopy) return
    const token = text === null ? undefined : PlanToken.of(text)
    if (token) await this.#keep(run, this.#here(), token)
    else this.#set(run, { why: NOT_COPIED })
  }
}

/** The one that `asked` replaces: the same account, else the same place on this computer. */
const same = (all: readonly PlanApproval[], { agent, account, email }: Asked) =>
  all.find((one) => one.agent === agent && (one.email && email ? one.email.toLowerCase() === email.toLowerCase() : one.account === account))

/** The server's login that `asked` connects again. */
const loginFor = (kept: Kept, asked: Asked) => same(kept.logins.map((one) => ({ ...one, account: kept.accounts[one.id] })), asked)

function newId(mine: readonly PlanApproval[]): string {
  let at = Date.now()
  while (mine.some(({ id }) => id === `c_${at}`)) at++
  return `c_${at}`
}
