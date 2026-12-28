import { execFile } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import type { Holding } from '@shared/contract'
import { heldBy } from '@shared/engineUpdate'
import { CallError, type Client } from '@shared/nexus-kit/protocol/client'
import type { SessionRow, Terminal } from '@shared/nexus-kit/protocol/types'
import { queueOf } from '@shared/stop'

// When an engine from before an app update may make way for the one this app came with. It works for the person and
// outlives the app, so it is asked (`host_reserve`), and that is the last word. Up to nexus 607a9e18 it says yes too
// early: a program in the person's own terminal and a command that waits for their OK do not hold it. So for an engine
// without the `engineUpdate` feature the app looks at these itself first (`ours`),
// and notes what the person leaves behind when they switch to another organization (`#leave` in ./local.ts).

/** How often a busy engine is asked again. */
export const LOOK_MS = 15_000
/** How long the person has not used an engine that still serves: they may be between two messages. As in today's Desktop. */
export const QUIET_MS = 60_000

/** Asks the running engine, in version 1 of its protocol. */
export type Ask = <T>(call: string, args: Record<string, unknown>) => Promise<T>
export interface Hello {
  version: string
  features?: readonly string[]
}

interface Status {
  /** Those of the organization that is signed in. `status` is `approval` while the agent waits for an answer. */
  sessions: { id: string; title?: string; status?: string }[]
  /** Commands, helper agents and wake-ups that are left. */
  activeWork?: boolean
  /** When the person last used it, on its own clock. */
  interactedAt?: number | null
  /** What works or waits in every organization. A question and a message that waits are a `turn` too. */
  holds?: { thread: string; activity: string }[]
  /** When the last turn ended. Null while one runs, or asks. */
  idleSince?: number | null
}

/** What the engine itself says that it works on. */
export async function workOf(ask: Ask): Promise<{ waitsFor: Holding[]; used: number | null }> {
  const { sessions, activeWork, interactedAt } = await ask<Status>('host_status', {})
  const turns = sessions.map(({ id, title }): Holding => ({ kind: 'turn', session: id, title: title || 'New session' }))
  return { waitsFor: turns.length || !activeWork ? turns : [{ kind: 'work' }], used: interactedAt ?? null }
}

/**
 * Closes the engine to new work for its stop. Empty: it may stop now, and has 2 minutes for that. Else what holds it.
 * `client`: the same engine over the core protocol. `elsewhere`: what is known of the organizations it does not show.
 */
export async function reserve(ask: Ask, client: Client, { features }: Hello, elsewhere: Holding[] = []): Promise<Holding[]> {
  const { waitsFor } = await workOf(ask)
  if (waitsFor.length) return waitsFor
  const before = await ours(client)
  if (before.length) return before
  if (elsewhere.length && !saysItself(client)) return elsewhere
  // Without the call, what it said above is all there is.
  if (features?.includes('reserve')) {
    try {
      // `update` alone lets a program in a terminal go, and `sleep` does not. Asked first, its refusal reserves nothing.
      for (const why of saysItself(client) ? ['update'] : ['sleep', 'update']) await ask('host_reserve', { for: why })
    } catch (error) {
      return heldBy((error as Error).message)
    }
  }
  // Right before the stop once more: a reserved engine starts no turn, but still opens a terminal.
  return ours(client)
}

/** What ends by itself, as a refusal names it (nexus, lease.rs). */
const ENDS_ITSELF = /command runs|sub-agent runs|sets itself up|being installed or updated/
/** How long an engine may go on whose work nobody can tell from none. */
export const UNSURE_MS = 60 * 60_000

/**
 * Where nobody may use sessions any more: what an engine still does. `works`: something that ends by itself. `unsure`:
 * it may, and nobody can tell. `rests`: at most a question, a message that the person paused or a shell with nothing in
 * it is left. Nobody comes for these, and they would hold it for ever. The store keeps the session, and what was not sent.
 */
export async function atWork(ask: Ask, client: Client, { features }: Hello, elsewhere: Holding[] = []): Promise<{ is: 'works' | 'unsure' | 'rests'; since: number | null }> {
  const { sessions, holds = [], idleSince = null, activeWork } = await ask<Status>('host_status', {})
  const being = (is: 'works' | 'unsure' | 'rests', since = idleSince) => ({ is, since })
  // One that waits for sessions it started is only as busy as they are.
  const waits = new Set(holds.flatMap(({ thread, activity }) => (activity === 'linked' ? [thread] : [])))
  if (sessions.some(({ id, status }) => status !== 'approval' && !waits.has(id))) return being('works')
  const tells = saysItself(client)
  const refusal = features?.includes('reserve') ? await ask('host_reserve', { for: tells ? 'update' : 'sleep' }).then(() => '', (error: Error) => error.message) : undefined
  if (refusal === undefined) return being(activeWork ? 'unsure' : 'rests')
  if (ENDS_ITSELF.test(refusal)) return being('works')
  if (tells || TELLS) {
    if (/runs in your shell/.test(refusal)) return being('works')
  } else {
    const open = [...(await ours(client)), ...elsewhere].filter(({ kind }) => ['command', 'terminal', 'unknown'].includes(kind))
    if (open.some(({ kind, elsewhere }) => kind === 'command' && !elsewhere)) return being('works')
    if (open.length) return being('unsure')
  }
  // No turn runs here, so one of ours that is left is a message that waits. In another organization it may be a turn.
  const left = holds.filter(({ thread, activity }) => activity === 'turn' && !sessions.some(({ id }) => id === thread))
  const own = left.length ? await rowsOf(client).then((rows) => new Set(rows.map(({ id }) => id)), () => new Set<string>()) : undefined
  // Since when is not known: the last turn is that of this organization.
  return left.some(({ thread }) => !own!.has(thread)) ? being('unsure', null) : being('rests')
}

/** A shell with nothing in it can be told from a busy one only on Linux. Elsewhere each open one may be busy. */
const TELLS = process.platform === 'linux'

/** The engine tells what holds its update, in every organization. */
export const saysItself = (client: Client) => !!client.hello()?.features?.includes('engineUpdate')

async function rowsOf(client: Client): Promise<SessionRow[]> {
  const rows: SessionRow[] = []
  let cursor: string | null | undefined
  do {
    const page = await client.call('listSessions', { limit: 200, ...(cursor && { cursor }) })
    rows.push(...page.rows)
    cursor = page.next
  } while (cursor)
  return rows
}

/** What holds an update in the organization that the engine is signed in to. */
export async function ours(client: Client): Promise<Holding[]> {
  try {
    const rows = await rowsOf(client)
    if (saysItself(client)) return []
    const found: Holding[] = []
    // A few at a time, so a long list does not hold up what else the engine does.
    const left = [...rows]
    await Promise.all(Array.from({ length: 8 }, async () => {
      for (let row = left.pop(); row; row = left.pop()) found.push(...(await inRow(client, row)))
    }))
    return found
  } catch (error) {
    // An engine that cannot say may have a terminal open. A connection that dropped says nothing: look again later.
    if (error instanceof CallError && error.kind === 'refused') return [{ kind: 'terminal' }]
    throw error
  }
}

/**
 * By our own mark, never by the command's name. A hidden `git` or `gh` command of this app's older builds on Windows (`runInTerminal`, always 500 by
 * 50). It waits for ever for the cursor's place, the 4 bytes it said, and would hold every update. The app gives such a
 * command a minute at most, so nobody waits for it any more.
 */
const isStuck = ({ state, command, cols, rows, head, createdAt }: Terminal) =>
  process.platform === 'win32' && state === 'running' && !!command && cols === 500 && rows === 50 && head <= 4 && Date.now() - Date.parse(createdAt) > 2 * 60_000

async function inRow(client: Client, { id: session, title, busy, openPrompts, queued }: SessionRow): Promise<Holding[]> {
  const is = (kind: Holding['kind']): Holding => ({ kind, session, title: title || 'New session' })
  if (busy) return [is('turn')]
  if (openPrompts > 0) return [is('question')]
  // Messages that the person paused stay in the engine's store, and wait there through any stop. The others go out now.
  if (queued > 0 && (await queueOf(client, session)).some(({ held }) => !held)) return [is('turn')]
  const { terminals } = await client.call('listTerminals', { session }).catch((error: unknown) => {
    // It has no terminals at all, or the session is gone.
    if (error instanceof CallError && ['unknown_call', 'session_not_found'].includes(error.code ?? '')) return { terminals: [] }
    throw error
  })
  const stuck = terminals.filter(isStuck)
  await Promise.all(stuck.map(({ id }) => client.call('closeTerminal', { session, terminal: id, idempotencyKey: randomUUID() })))
  return terminals.flatMap((terminal): Holding[] => {
    const { state, command } = terminal
    if (stuck.includes(terminal)) return []
    if (state === 'awaitingUser') return [is('question')]
    if (state !== 'running' && state !== 'starting') return []
    return command ? [is('command')] : TELLS ? [] : [{ kind: 'terminal', session }]
  })
}

/** The version of an engine's program, such as `0.15.3+075daa9`. Undefined: it does not say. */
export const versionOf = (program: string): Promise<string | undefined> =>
  new Promise((resolve) => execFile(program, ['--version'], { timeout: 10_000, windowsHide: true }, (error, out) => resolve(error ? undefined : /(\d+\.\d+\.\d+\S*)\s*$/.exec(out.trim())?.[1])))
