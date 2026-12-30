import type { Approving, PlanApproval, PlanDelivery, PlansApi } from '@shared/contract'
import { type Gateway, GatewayError } from '@shared/gateway'
import { endAttempt, readAttempt, startChatgpt } from '@shared/planConnect'
import { Deliveries } from '@shared/planDeliveries'
import { endOnMachines, refusalOf } from '@shared/planLogins'
import { giveSealed } from '@shared/planMachine'
import { PlanToken, withoutTokens } from '@shared/planToken'

// Connecting a plan on the website, where no host runs Claude (src/host/plans is the desktop app's). ChatGPT: the person
// types a code on ChatGPT's page. Claude: they run `claude setup-token` themselves and paste what it prints. The token
// stays in this browser (./planKeep.ts), and this page gives it to the machine of each of their sessions on that plan,
// sealed, so that no server of Nexus can read it. It is in no store of the page and not in the view.

const EVERY = 3_000
const RUN = 'Run this in a terminal on a computer that has Claude Code. It opens Claude in your browser and then prints a token. Paste the token here. It stays in this browser.'
const NOT_IT = "That isn't a token from “claude setup-token”. Copy the whole token, then paste it again."

interface Run {
  view: Approving
  /** The server's login that this connects again. */
  login?: string
  stop?(): void
}

/** The id of the Claude plan that this browser has. */
export const HERE = 'c_browser'
/** What this browser keeps, of one person at a time (./planKeep.ts). */
export interface PlanKeep {
  keepPlan(person: string, token: PlanToken): Promise<void>
  keptPlan(person: string): Promise<PlanToken | undefined>
  hasPlan(person: string): Promise<boolean>
  dropPlan(person: string): Promise<void>
}
const NOBODY = "Nexus doesn't know yet who is signed in. Wait a moment, then try again."

/** `tell`: the view changed, or what is kept. `who`: the person at Gateway, undefined until it is known. */
export function plansPage(gateway: Gateway, who: () => string | undefined, keep: PlanKeep, tell: () => Promise<void>, every = EVERY) {
  const machines = new Deliveries(() => void tell())
  const runs = new Map<string, Run>()
  let count = 0
  const now = (run: Run) => runs.get(run.view.agent) === run
  const set = (run: Run, change: Partial<Approving>) => {
    if (!now(run)) return
    run.view = { ...run.view, ...change }
    void tell()
  }
  const over = (run: Run) => {
    if (!now(run)) return
    runs.delete(run.view.agent)
    void tell()
  }
  const fail = (run: Run, error: unknown, words: string) => set(run, { state: 'failed', link: undefined, code: undefined, why: refusalOf(error, run.view.agent) ?? (error instanceof GatewayError ? withoutTokens(error.message) : words) })

  async function chatgpt(run: Run) {
    let id = ''
    run.stop = () => void (id && endAttempt(gateway, id).catch(() => {}))
    try {
      let at = await startChatgpt(gateway, run.login)
      id = at.id
      // Stopped while the server answered.
      if (!now(run)) return run.stop()
      if (at.state === 'waiting') set(run, { state: 'waiting', link: at.link || undefined, code: at.code, codeEndsAt: at.endsAt })
      while (at.state === 'waiting') {
        await new Promise((resolve) => setTimeout(resolve, every))
        if (!now(run)) return
        if (at.endsAt && Date.parse(at.endsAt) < Date.now()) at = { ...at, state: 'expired' }
        else
          at = await readAttempt(gateway, id).catch((error: unknown) => {
            // A dropped connection does not end what the person approves right now.
            if (error instanceof GatewayError && (error.status === 0 || error.status >= 500)) return at
            throw error
          })
      }
      if (at.state === 'connected' || at.state === 'cancelled') return over(run)
      const late = at.state === 'expired'
      set(run, { state: 'failed', link: undefined, code: undefined, late, why: late ? 'The code expired.' : at.why || 'ChatGPT did not connect. Try again.' })
    } catch (error) {
      fail(run, error, 'ChatGPT did not connect. Try again.')
    }
  }

  return {
    /** The Claude plan of this browser. */
    async kept(): Promise<PlanApproval[]> {
      const person = who()
      return person && (await keep.hasPlan(person)) ? [{ id: HERE, agent: 'claude', kept: 'computer' }] : []
    },
    machines: (): Record<string, PlanDelivery> => machines.all,
    /** Gives the session's machine the Claude plan, if it waits for one. `woke`: the session works, so its machine is up or about to be. */
    give(session: string, woke = false): void {
      const person = who()
      if (person) machines.start(session, 'claude', true, (goesOn) => giveSealed(() => gateway, session, () => keep.keptPlan(person), () => goesOn() && who() === person, every, woke), (error) => (error instanceof GatewayError ? withoutTokens(error.message) : undefined))
    },
    async forget(): Promise<void> {
      const person = who()
      if (!person) return
      const token = await keep.keptPlan(person)
      // First, so that a machine that asks again gets none.
      await keep.dropPlan(person)
      await endOnMachines(gateway).catch(async (error: unknown) => {
        // Its machines still have it: the plan stays in the list, to disconnect once more.
        if (token && who() === person) await keep.keepPlan(person, token)
        throw error
      })
    },
    approving: () => [...runs.values()].map(({ view }) => view),
    approve({ agent, account }: PlansApi['plans.approve']['params']): void {
      runs.get(agent)?.stop?.()
      const run: Run = { view: { id: `web:${++count}`, agent, account, state: 'starting' }, login: account.startsWith('pln_') ? account : undefined }
      runs.set(agent, run)
      if (agent === 'claude') return set(run, { state: 'failed', byCopy: true, why: RUN })
      set(run, {})
      void chatgpt(run)
    },
    cancel(agent: string): void {
      const run = runs.get(agent)
      if (!run) return
      run.stop?.()
      over(run)
    },
    async paste(text: string): Promise<void> {
      const run = runs.get('claude')
      if (!run?.view.byCopy) return
      const token = PlanToken.of(text)
      if (!token) return set(run, { why: NOT_IT })
      set(run, { state: 'reading', byCopy: undefined, why: undefined })
      try {
        const person = who()
        if (!person) throw new Error(NOBODY)
        await keep.keepPlan(person, token)
        over(run)
      } catch (error) {
        fail(run, error, error instanceof Error ? withoutTokens(error.message) : "Couldn't connect. Try again.")
      }
    },
  }
}
