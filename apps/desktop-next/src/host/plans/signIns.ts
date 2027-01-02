import type { Gateway } from '@shared/gateway'
import { GatewayError } from '@shared/gateway'
import { list, num, obj, seg, str } from '@shared/rest/read'
import { log } from '../log'

// A personal bot on its owner's Claude plan is one long conversation, on a machine the server keeps for it. So is each
// recent chat of the person's Nexus on that plan. The server holds no Claude login, so this app gives that machine the
// login once, and tells the server it did. The same goes for each plan worker the bot starts. This never starts,
// claims or sends a run.
//
// Each look reads `GET /v1/bots/plan/sign-ins?nexusChats=true`: the bots, chats and workers that wait for this
// computer. For a bot or a chat, it asks the server for the machine first (`POST …/conversation/sign-in`, with the
// chat's `botSessionId`), unless the server named one already. It gives that machine the login of the account the
// server names, then says so (`…/conversation/signed-in`, or a worker's `…/workers/{session}/signed-in`). A server
// that does not know chats lists none, and its Nexus chats run per run.
//
// A hand-over that fails waits before the next try, longer each time, and the log says why once for each new reason.
// A machine that is still coming up is the usual first answer: the log says so once, at info.

/** Why a machine did not get the login from this computer. */
export type Refusal =
  /** This computer gives no plan to a bot now: signed out, the server was not read, or it has Claude plans off. */
  | 'plans-off'
  /** The server names an account whose token this computer does not hold: another computer signed it in. */
  | 'no-token'
  /** The machine answered, and did not keep the login. */
  | 'not-kept'

/** What a look needs from the person's plans (./index.ts). */
export interface ForSignIns {
  /** The approval a new conversation signs in with, by its id. Undefined: no Claude plan is kept on this computer. */
  account(): string | undefined
  /** Gives `machine` the login of approval `account`. A refusal says why it did not. */
  give(machine: string, account: string): Promise<'given' | Refusal>
}

export type Entry =
  | { kind: 'generation'; bot: string; generation?: number; machine?: string; account?: string }
  | { kind: 'chat'; bot: string; chat: string; generation?: number; machine?: string; account?: string }
  | { kind: 'worker'; bot: string; generation?: number; session: string; machine: string; account: string }

/** The entries of a sign-ins answer that this app can act on. */
export function entriesOf(answer: unknown): Entry[] {
  return list(answer, 'entries').flatMap((one): Entry[] => {
    const bot = str(one.botId)
    if (!bot) return []
    const generation = num(one.generation)
    const machine = str(one.machineId) || undefined
    const account = str(one.accountId) || undefined
    if (one.kind === 'generation') return [{ kind: 'generation', bot, generation, machine, account }]
    const chat = str(one.botSessionId)
    if (one.kind === 'chat' && chat) return [{ kind: 'chat', bot, chat, generation, machine, account }]
    const session = str(one.workerSessionId)
    if (one.kind === 'worker' && session && machine && account) return [{ kind: 'worker', bot, generation, session, machine, account }]
    return []
  })
}

/** The first wait after a failed hand-over: about one look. */
export const FIRST_WAIT_MS = 30_000
/** The longest wait between two tries of the same one. */
export const MOST_WAIT_MS = 10 * 60_000

/** What one entry's last failures were: its reason, how many in a row, and when it may be tried again. */
interface Failing {
  why: string
  times: number
  until: number
}

/** One entry's sign-in failed. `why` is what the log says. */
class Failed extends Error {
  constructor(readonly why: string) {
    super(why)
  }
}

export class SignIns {
  /** The bots, chats and workers whose sign-in runs now: one at a time each. */
  readonly #running = new Set<string>()
  readonly #failing = new Map<string, Failing>()

  constructor(
    private readonly plans: ForSignIns,
    private readonly now: () => number = Date.now,
  ) {}

  /** One look. Answers what it signed in, for the tests and the log. */
  async look(gateway: Gateway): Promise<string[]> {
    let answer: unknown
    try {
      answer = await gateway.get('/v1/bots/plan/sign-ins?nexusChats=true')
    } catch (error) {
      // An older server has no such call: nothing waits for this computer there.
      if (error instanceof GatewayError && (error.status === 404 || error.code === 'bot_conversation_off')) return []
      throw error
    }
    const entries = entriesOf(answer)
    const listed = new Set(entries.map(keyOf))
    // One that is not listed any more is done, or gone: its next failure starts over.
    for (const key of this.#failing.keys()) if (!listed.has(key)) this.#failing.delete(key)
    const done: string[] = []
    for (const entry of entries) {
      const key = keyOf(entry)
      if (this.#running.has(key) || this.now() < (this.#failing.get(key)?.until ?? 0)) continue
      this.#running.add(key)
      try {
        await this.#signIn(gateway, entry)
        if (this.#failing.delete(key)) log('info', `${whose(entry)} got its plan after all`)
        done.push(key)
      } catch (error) {
        this.#failed(entry, key, error)
      } finally {
        this.#running.delete(key)
      }
    }
    return done
  }

  /** Waits longer after each failure in a row, and logs a reason once, when it is new. */
  #failed(entry: Entry, key: string, error: unknown) {
    const why = error instanceof Failed ? error.why : error instanceof GatewayError ? `${error.code ?? error.status}` : error instanceof Error ? error.message : 'unknown'
    const before = this.#failing.get(key)
    const times = (before?.times ?? 0) + 1
    this.#failing.set(key, { why, times, until: this.now() + Math.min(FIRST_WAIT_MS * 2 ** (times - 1), MOST_WAIT_MS) })
    if (before?.why === why) return
    const comingUp = error instanceof GatewayError && error.code === 'host_offline'
    log(comingUp ? 'info' : 'warn', `${whose(entry)} did not get its plan: ${comingUp ? 'its machine is still coming up' : why}`)
  }

  async #signIn(gateway: Gateway, entry: Entry): Promise<void> {
    if (entry.kind === 'worker') {
      await this.#give(entry.machine, entry.account)
      await gateway.post(`/v1/bots/${seg(entry.bot)}/workers/${seg(entry.session)}/signed-in`, { machineId: entry.machine, accountId: entry.account }, {})
      return
    }
    const chat = entry.kind === 'chat' ? { botSessionId: entry.chat } : {}
    let { generation, machine, account } = entry
    if (generation === undefined || !machine || !account) {
      const asked = account ?? this.plans.account()
      if (!asked) throw new Failed('no Claude plan is kept on this computer')
      const reserved = obj(await gateway.post(`/v1/bots/${seg(entry.bot)}/conversation/sign-in`, { accountId: asked, ...chat }, {}))
      ;[generation, machine, account] = [num(reserved.generation), str(reserved.machineId), str(reserved.accountId)]
      if (generation === undefined || !machine || !account) throw new Failed('the server reserved no machine')
    }
    await this.#give(machine, account)
    await gateway.post(`/v1/bots/${seg(entry.bot)}/conversation/signed-in`, { generation, machineId: machine, accountId: account, ...chat }, {})
  }

  async #give(machine: string, account: string): Promise<void> {
    const given = await this.plans.give(machine, account)
    if (given !== 'given') throw new Failed(REFUSALS[given])
  }
}

const REFUSALS: Record<Refusal, string> = {
  'plans-off': 'this computer gives no plan to a bot now',
  'no-token': 'the account the server names is not on this computer',
  'not-kept': 'the machine did not keep it',
}

const keyOf = (entry: Entry) => (entry.kind === 'worker' ? entry.session : entry.kind === 'chat' ? entry.chat : entry.bot)
const whose = (entry: Entry) => (entry.kind === 'worker' ? "a bot worker's machine" : entry.kind === 'chat' ? "a Nexus chat's machine" : "a bot's machine")
