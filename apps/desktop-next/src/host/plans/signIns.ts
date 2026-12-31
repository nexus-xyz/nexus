import type { Gateway } from '@shared/gateway'
import { GatewayError } from '@shared/gateway'
import { list, num, obj, seg, str } from '@shared/rest/read'
import { log } from '../log'

// A personal bot on its owner's Claude plan is one long conversation, on a machine the server keeps for it. The server
// holds no Claude login, so this app gives that machine the login once, and tells the server it did. The same goes for
// each plan worker the bot starts. This never starts, claims or sends a run.
//
// Each look reads `GET /v1/bots/plan/sign-ins`: the bots and workers that wait for this computer. For a bot, it asks the
// server for the machine first (`POST …/conversation/sign-in`), unless the server named one already. It gives that
// machine the login of the account the server names, then says so (`…/conversation/signed-in`, or a worker's
// `…/workers/{session}/signed-in`). A machine that is still coming up refuses the login: the next look tries again.

/** What a look needs from the person's plans (./index.ts). */
export interface ForSignIns {
  /** The approval a new conversation signs in with, by its id. Undefined: no Claude plan is kept on this computer. */
  account(): string | undefined
  /** Gives `machine` the login of approval `account`. False: the machine did not keep it, or this computer has no token for it. */
  give(machine: string, account: string): Promise<boolean>
}

export type Entry =
  | { kind: 'generation'; bot: string; generation?: number; machine?: string; account?: string }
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
    const session = str(one.workerSessionId)
    if (one.kind === 'worker' && session && machine && account) return [{ kind: 'worker', bot, generation, session, machine, account }]
    return []
  })
}

export class SignIns {
  /** The bots and workers whose sign-in runs now: one at a time each. */
  readonly #running = new Set<string>()

  constructor(private readonly plans: ForSignIns) {}

  /** One look. Answers what it signed in, for the tests and the log. */
  async look(gateway: Gateway): Promise<string[]> {
    let answer: unknown
    try {
      answer = await gateway.get('/v1/bots/plan/sign-ins')
    } catch (error) {
      // An older server has no such call: nothing waits for this computer there.
      if (error instanceof GatewayError && (error.status === 404 || error.code === 'bot_conversation_off')) return []
      throw error
    }
    const done: string[] = []
    for (const entry of entriesOf(answer)) {
      const key = entry.kind === 'worker' ? entry.session : entry.bot
      if (this.#running.has(key)) continue
      this.#running.add(key)
      try {
        if (await this.#signIn(gateway, entry)) done.push(key)
      } catch (error) {
        log('warn', `a bot's machine did not get its plan${error instanceof GatewayError ? `: ${error.code ?? error.status}` : ''}`)
      } finally {
        this.#running.delete(key)
      }
    }
    return done
  }

  async #signIn(gateway: Gateway, entry: Entry): Promise<boolean> {
    if (entry.kind === 'worker') {
      if (!(await this.plans.give(entry.machine, entry.account))) return false
      await gateway.post(`/v1/bots/${seg(entry.bot)}/workers/${seg(entry.session)}/signed-in`, { machineId: entry.machine, accountId: entry.account }, {})
      return true
    }
    let { generation, machine, account } = entry
    if (generation === undefined || !machine || !account) {
      const asked = account ?? this.plans.account()
      if (!asked) return false
      const reserved = obj(await gateway.post(`/v1/bots/${seg(entry.bot)}/conversation/sign-in`, { accountId: asked }, {}))
      ;[generation, machine, account] = [num(reserved.generation), str(reserved.machineId), str(reserved.accountId)]
      if (generation === undefined || !machine || !account) return false
    }
    if (!(await this.plans.give(machine, account))) return false
    try {
      await gateway.post(`/v1/bots/${seg(entry.bot)}/conversation/signed-in`, { generation, machineId: machine, accountId: account }, {})
    } catch (error) {
      // The bot moved to another machine meanwhile: the next look signs that one in.
      if (error instanceof GatewayError && error.code === 'stale_generation') return false
      throw error
    }
    return true
  }
}
