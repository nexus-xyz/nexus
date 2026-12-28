import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { asksOf } from '@shared/view-models/attention'
import type { Row } from '@/models/sessions'
import { duration } from '@/lib/format'

// What a subsession's card, a fan-out's compare card and the crew line say and offer
// (GPUI: subsession_card/rules.rs, compare_card/rules.rs, crew_line.rs).

type ToolRow = Extract<Row, { kind: 'tool' }>

/** The session a `start_session` call made, or why a cloud start was refused. Undefined: the call keeps its own row. */
export type Started = { child: string } | { refused: string }

const START = /^(mcp__nexus_app__)?start_session$/

export function startedOf({ name, input, output, state }: Pick<ToolRow, 'name' | 'input' | 'output' | 'state'>): Started | undefined {
  if (!START.test(name) || output === undefined) return
  let answer: Record<string, unknown> = {}
  try {
    // A wrapper's words around the answer still read.
    answer = JSON.parse(output.slice(output.indexOf('{'), output.lastIndexOf('}') + 1)) as Record<string, unknown>
  } catch {
    // Not an answer: a refusal in words, or something else.
  }
  if (state === 'failed') {
    if (input.location !== 'cloud' && answer.location !== 'cloud') return
    const bare = output.trim().replace(/^<tool_use_error>([\s\S]*)<\/tool_use_error>$/, '$1')
    return { refused: typeof answer.message === 'string' ? answer.message : bare }
  }
  return answer.choice === 'new' && typeof answer.session_id === 'string' ? { child: answer.session_id } : undefined
}

export type CardState = 'running' | 'needs' | 'completed' | 'failed' | 'stopped'
export const WORDS: Record<CardState, string | undefined> = { running: undefined, needs: 'Needs input', completed: 'Completed', failed: 'Failed', stopped: 'Stopped' }
export const live = (state: CardState) => state === 'running' || state === 'needs'

/** Where a session stands. One not read yet was just started. */
export function stateOf(row: SessionRow | undefined): CardState {
  if (!row) return 'running'
  if (asksOf(row) > 0) return 'needs'
  const status = row.details?.status
  if (row.busy || row.background || row.state === 'starting' || status === 'starting') return 'running'
  if (row.state === 'failed' || status === 'failed') return 'failed'
  return status === 'interrupted' ? 'stopped' : 'completed'
}

/** How long it has run so far, or how long it ran. */
export function timeOf(row: SessionRow | undefined, state: CardState, at: number): string | undefined {
  if (!row) return
  const end = live(state) ? at : Date.parse(row.updatedAt)
  return duration(Math.max(0, end - Date.parse(row.createdAt)))
}

/** The branch it works on; a finished one says where it goes. */
export function branchLine(row: SessionRow | undefined, finished: boolean): string | undefined {
  const worktree = row?.details?.worktree
  if (!worktree?.branch) return
  return finished && worktree.base ? `${worktree.branch} → ${worktree.base.replace(/^origin\//, '')}` : worktree.branch
}

export function changesOf(row: SessionRow | undefined) {
  const changes = row?.details?.worktree?.changes
  return changes && (changes.files || changes.added || changes.removed) ? changes : undefined
}

export type Action = 'open' | 'message' | 'stop' | 'merge' | 'diff' | 'pull' | 'discard'
export const ACTION_WORDS: Record<Action, string> = { open: 'Open', message: 'Message', stop: 'Stop', merge: 'Merge into this branch', diff: 'Review diff', pull: 'Open PR', discard: 'Discard' }

/** A card's buttons, in order. The answers to a request are its own rows. */
export function actionsOf(state: CardState, row: SessionRow | undefined): Action[] {
  if (state === 'running') return row ? ['open', 'message', 'stop'] : ['open']
  if (state === 'needs') return ['open']
  const worktree = row?.details?.worktree
  if (!worktree || row?.details?.review) return ['open']
  if (worktree.removed) return ['open', 'pull']
  return [...(changesOf(row) ? (['merge', 'diff'] as const) : []), 'pull', 'discard']
}

/** What a merge did, in words. */
export function mergeWords(title: string, merge: { kind: string; into: string; paths?: string[] }): string {
  if (merge.kind === 'merged') return `Merged “${title}” into ${merge.into}.`
  if (merge.kind === 'upToDate') return `${merge.into} already has everything “${title}” did.`
  const paths = merge.paths ?? []
  const named = paths.slice(0, 3).join(', ') + (paths.length > 3 ? ` and ${paths.length - 3} more` : '')
  return `Couldn't merge “${title}”: it conflicts with ${merge.into} in ${named}. The merge was undone, so ${merge.into} is as it was.`
}

// ---- A fan-out: one task sent to several agents or models

export type AttemptState = CardState | 'discarded'

/** The attempts one turn made at one task, oldest first. A card needs two at least. */
export function fanOutOf(parent: string, child: string, sessions: readonly SessionRow[], prompts: ReadonlyMap<string, string>): SessionRow[] | undefined {
  const own = sessions.find((row) => row.id === child && row.parent === parent)
  const group = own?.details?.group
  const task = prompts.get(child)
  if (!group || !task) return
  const members = sessions.filter((row) => row.parent === parent && row.details?.group === group && prompts.get(row.id) === task)
  return members.length < 2 ? undefined : members.sort((a, b) => a.createdAt.localeCompare(b.createdAt) || a.id.localeCompare(b.id))
}

/** What each subsession was asked, from the calls that started them. */
export function promptsOf(rows: readonly Row[]): Map<string, string> {
  const prompts = new Map<string, string>()
  for (const row of rows) {
    if (row.kind !== 'tool') continue
    const started = startedOf(row)
    if (started && 'child' in started) prompts.set(started.child, typeof row.input.prompt === 'string' ? row.input.prompt.trim() : '')
  }
  return prompts
}

export const attemptState = (row: SessionRow): AttemptState => (row.archived ? 'discarded' : stateOf(row))

export function compareHeader(attempts: readonly SessionRow[]): string {
  const states = attempts.map(attemptState)
  const count = (state: AttemptState) => states.filter((one) => one === state).length
  return [attempts[0]?.title, `${attempts.length} attempts`, `${count('completed')} done`, count('failed') ? `${count('failed')} failed` : ''].filter(Boolean).join(' · ')
}

export function attemptActions(row: SessionRow): ('keep' | 'diff' | 'open')[] {
  const state = attemptState(row)
  if (state === 'running' || state === 'needs') return ['open']
  if (state === 'discarded') return []
  const worktree = row.details?.worktree
  if (!worktree || worktree.removed || row.details?.review) return ['open']
  return state === 'completed' ? ['keep', 'diff'] : ['diff']
}

// ---- The crew under a session

export const BY_YOU = 'Stopped by you'

export interface Crew {
  /** Every session below it that still works or waits, at any depth. */
  running: number
  /** What Stop reaches: the whole tree from an idle parent, only its working children from a running one. */
  stop: string[]
  notes: string[]
}

export function crewOf(session: SessionRow, sessions: readonly SessionRow[]): Crew {
  const byId = new Map(sessions.map((row) => [row.id, row]))
  const children = (id: string) => sessions.filter((row) => row.parent === id && !row.archived)
  const below = (id: string, seen = new Set<string>()): SessionRow[] =>
    children(id).flatMap((row) => (seen.has(row.id) ? [] : (seen.add(row.id), [row, ...below(row.id, seen)])))
  const running = below(session.id).filter((row) => live(stateOf(row))).length
  const stop = !running
    ? []
    : session.busy
      ? children(session.id).filter((row) => live(stateOf(row)) || below(row.id).some((one) => live(stateOf(one)))).map((row) => row.id)
      : [session.id]

  let root = session
  for (const seen = new Set<string>(); root.parent && byId.has(root.parent) && !seen.has(root.id); ) {
    seen.add(root.id)
    root = byId.get(root.parent)!
  }
  const details = session.details
  const notes: string[] = []
  if (details?.paused) {
    const limit = details.spendLimit
    const why = !limit ? 'Paused: no new results for a while' : limit.capUsd != null ? `Spend cap of $${limit.capUsd} reached ($${limit.spentUsd.toFixed(2)} spent)` : 'Spend cap reached'
    notes.push(`${why} · ${root.id === session.id ? 'send a message to continue' : `send a message in “${root.title}” to continue`}`)
  } else if (details?.halted === 'person') notes.push(BY_YOU)
  else if (details?.halted === 'parent') notes.push(`Stopped with ${byId.get(session.parent ?? '')?.title ?? 'its parent'}`)
  const unread = details?.unreadResults ?? 0
  if (unread > 0 && !session.busy) notes.push(unread === 1 ? '1 result will be sent with your next message' : `${unread} results will be sent with your next message`)
  return { running, stop, notes }
}
