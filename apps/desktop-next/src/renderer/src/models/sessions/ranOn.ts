import { useEffect } from 'react'
import type { SessionRow, SessionStart } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { useAgents } from '../agents'
import { useOffered } from '../engineSettings'
import { bySession, kept } from '../kept'
import { knownSession, useServerOf, useSessionRow } from './lists'
import { type LiveSession, useLive, wholeness } from './live'
import type { Row } from './timeline'

// Which account a session of this computer ran on, for an engine from before three fixes (nexus #3007, #3008, #3009, all
// in the pin a05dca41). The app can meet one: an engine that runs already is not replaced at once. There an agent forgets
// on the way back to an account, and a session can leave the account the person picked, so the app watches and tells.
// A fixed engine needs none of it: only its switch near a limit moves a session by itself, and the transcript says so.
// Of a session there the app keeps one thing, that its start named the account (`named`), which no row says.
//
// No word of the hello names the fixes. `sharedMemory` came to nexus main right after the last of them (#2982), so an
// engine that says it has all three. One that has them and does not say it is treated as an older one: that costs a
// word too many, and never another payer.
const FIXED = 'sharedMemory'
const fixed = () => core('local').hello()?.features?.includes(FIXED) === true

interface Ran {
  agent: string
  /** Who paid when the person last had a say: they started it, picked it, kept it, or first opened the session here. */
  held: string
  /** Every account that a turn was seen on. */
  been: string[]
  /** It started here, and nobody picked since: a turn that ended ran on `held`, also one too short to be seen running. */
  started?: boolean
  /** Its start named the account, so the engine never moves it by itself. A later pick follows the switch near a limit. */
  named?: boolean
  /** The account that a limit stopped here, and until when. The engine's own list of accounts learns it minutes later. */
  spent?: { account: string; until: string }
}
const useRan = kept<Ran>('ranOn', { session: bySession })

/** The sessions whose account the person changes now. The row can change before the answer. */
const picking = new Set<string>()

/** Its plan account by the engine's id ('': the agent's own sign-in), or `nexus:` and the provider. */
const payerOf = (row: SessionRow) => (row.details?.provider?.startsWith('subscription') ? (row.details.account ?? '') : `nexus:${row.details?.provider ?? ''}`)
/** The engine chooses the account as the agent first starts. Before that the row names none, which looks like the agent's own. */
const chosen = (row: SessionRow) => !!row.details?.provider && (!!row.details.loaded || !!row.lastTurn)

function hold(session: string, agent: string, held: string, more?: Pick<Ran, 'started' | 'named'>) {
  const was = useRan.getState()[session]
  useRan.put(session, { agent, held, been: was?.agent === agent ? was.been : [], ...more, ...(was?.agent === agent && was.spent && { spent: was.spent }) })
}

/** The person changes who pays for `session`. Call the answer once it is done, or refused. The row in the server's own
 *  answer can leave out who pays, so what counts is the pick. */
export function picks(session: string, { agent, account }: { agent?: string | null; account?: string | null }): (did: boolean) => void {
  const runs = agent ?? knownSession(session)?.row.agent
  picking.add(session)
  return (did) => {
    picking.delete(session)
    if (!did || !runs) return
    if (fixed()) useRan.put(session, undefined)
    else if (account != null) hold(session, runs, account)
    // Another agent, and no account named: the first one that it is seen on is the one to keep.
    else useRan.put(session, undefined)
  }
}

/** The person started it here: on the account that the server answered, else where new sessions of its agent start. */
export function startedOn(session: string, { agent, provider, planAccount }: SessionStart) {
  if (!agent.value || !provider.value?.startsWith('subscription')) return
  if (fixed() && planAccount?.from !== 'asked') return
  if (planAccount?.value != null) return hold(session, agent.value, planAccount.value, { started: true, ...(planAccount.from === 'asked' && { named: true }) })
  const starts = useAgents.getState().agents?.find((one) => one.agent === agent.value)?.accounts?.find((one) => one.starts)
  if (starts) hold(session, agent.value, starts.id, { started: true })
}

/** Whether the open session waits at a limit though the switch is on: its start named the account. */
export const useNamed = (session: string) => useRan((all) => !!all[session]?.named)

/** The person saw who pays now, and it is fine. */
export function keepPayer(row: SessionRow) {
  if (row.agent) hold(row.id, row.agent, payerOf(row))
}

/** What to note about it now. Undefined: nothing new. */
export function noted(was: Ran | undefined, row: SessionRow): Ran | undefined {
  if (!row.agent || !chosen(row)) return undefined
  const now = payerOf(row)
  // Another agent took over: only a person does that, and they saw who pays.
  if (was?.agent !== row.agent) return { agent: row.agent, held: now, been: [now] }
  // An account that was picked and never used is none that it ran on.
  const ran = row.busy || now !== was.held || (was.started && !!row.lastTurn)
  const until = row.limited?.resetsAt
  // The row tells of a limit until the next message, also when the person has picked another account since.
  const spent = until && String(until) !== was.spent?.until ? { account: now, until: String(until) } : was.spent
  const been = !ran || was.been.includes(now) ? was.been : [...was.been, now]
  return been === was.been && spent?.account === was.spent?.account && spent?.until === was.spent?.until ? undefined : { ...was, been, ...(spent && { spent }) }
}

/** It runs on another account than the person last picked or saw. `from`, `to`: as `payerOf`. */
export function movedOf(was: Ran | undefined, row: SessionRow): { from: string; to: string; spentUntil?: string } | undefined {
  if (!was || was.agent !== row.agent || !chosen(row)) return undefined
  const to = payerOf(row)
  return to === was.held ? undefined : { from: was.held, to, spentUntil: was.spent?.account === was.held ? was.spent.until : undefined }
}

/** Notes who pays for the open session, and says when that is not who the person picked. Only with an older engine. */
export function useMoved(session: string) {
  const row = useSessionRow(session)
  const older = useOffered(FIXED) === false
  const here = useServerOf(session) === 'local' && older && !!row
  const was = useRan((all) => all[session])
  const next = here && !picking.has(session) ? noted(was, row) : undefined
  useEffect(() => {
    if (next) useRan.put(session, next)
  })
  return here && !picking.has(session) ? movedOf(was, row) : undefined
}

const FIRST = 'The conversation and files stay.'
const BEFORE = 'The files stay. This session ran on it before, so the agent may not remember what was done since.'
const MAYBE = 'The files stay. If this session ran on it before, the agent may not remember what was done since.'

/** The lines of the transcript that tell of another account or agent, and a message that was replaced: it can hide such a line. */
const tells = (row: Row) => (row.kind === 'note' && /^(Moved to|Running on|Switched (back )?to) /.test(row.text)) || (row.kind === 'user' && !!row.earlier)

/** Whether the session is known to have stayed on one account: all of it is here, and no line tells of a move. */
const stayed = (live: LiveSession) => wholeness(live) === 'whole' && !live.settled.some(tells)

/** What a session keeps on `account`. Only of one that `stayed` can the app know that this is the first move. */
export function keeps(been: readonly string[], stayed: boolean, account: string): string {
  if (been.includes(account)) return BEFORE
  return stayed && been.length <= 1 ? FIRST : MAYBE
}

/** What the open session keeps on another account, said before the person picks it. */
export function useKeeps(session: string): (account: string) => string {
  const been = useRan((all) => all[session]?.been)
  const older = !useOffered(FIXED)
  const local = useServerOf(session) === 'local'
  const one = useLive(session, stayed)
  // A cloud machine keeps one conversation for all accounts.
  return (account) => (local && older ? keeps(been ?? [], one, account) : FIRST)
}
