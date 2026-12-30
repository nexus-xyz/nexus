import type { Alone, Conversation, Run, RunEvent, Turn } from '@shared/rest/bots'

// A bot that keeps one conversation: each message or event is a turn of it, and all turns share one session. The rules
// and most words are from the desktop app's own (nexus #2395, #2481, #2522, #2753).

/** Their own message, or Run now: it goes before the events, and the bot always answers it. */
export const byPerson = ({ kind }: Turn) => kind === 'message' || kind === 'run_now'
const over = ({ status }: Run) => status !== 'queued' && status !== 'running'

/** Gateway runs what is no turn first, then the person's messages, then the events. */
export const rankOf = ({ turn }: Run) => (!turn ? 0 : byPerson(turn) ? 1 : 2)

/** The session that holds a turn. */
export const placeOf = ({ turn }: Run, talk: Conversation | undefined) => turn && (turn.session ?? (talk?.generation === turn.generation ? talk.session : undefined))

/** The part of its session's `events` that is this turn's. One without an end stops before `next`, where the next turn starts. */
export function partOf(events: readonly RunEvent[], { start, end }: Turn, next: number | undefined): readonly RunEvent[] {
  if (start === undefined) return []
  const last = end ?? (next === undefined ? Infinity : next - 1)
  return events.filter(({ seq }) => seq >= start && seq <= last)
}

const NAMES: Record<string, string> = { time: 'Schedule', github: 'GitHub', slack: 'Slack', linear: 'Linear', webhook: 'Webhook', bot: 'Another bot', manual: 'Run now', worker: 'A session it started' }
export const sourceName = (source: string) => (Object.hasOwn(NAMES, source) ? NAMES[source]! : 'Event')
/** `pull_request.opened` is "Pull request opened". */
export function kindWords(kind: string) {
  const words = kind.replace(/[_.-]+/g, ' ').trim()
  return words.charAt(0).toUpperCase() + words.slice(1)
}
const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()
/** What the event says of itself. Gateway titles one that says nothing by its source ("webhook"): that is its name, not a title. */
function saidBy({ title, source, event }: Turn, message?: string) {
  const isName = (words: string) => same(words, source) || same(words, sourceName(source))
  return [title, message, event && kindWords(event)].find((words) => words?.trim() && !isName(words)) ?? ''
}
/** What a turn's event says, with how many there were. Empty: its source is all there is to say. */
export function eventTitle(turn: Turn, message?: string) {
  const title = saidBy(turn, message)
  return turn.merged > 1 ? [`${turn.merged} events`, title].filter(Boolean).join(' · ') : title
}
/** An event's row: its source, its kind and its title, and no word twice. */
export function eventWords(turn: Turn, message?: string) {
  const name = sourceName(turn.source)
  const kind = turn.event && kindWords(turn.event)
  const twice = !kind || [name, turn.source, saidBy(turn, message)].some((words) => same(words, kind))
  return { name, kind: twice ? undefined : kind, title: eventTitle(turn, message) }
}

const ALONE: Record<Alone, string> = {
  image: "This ran on its own: the bot's conversation can't take pictures.",
  start_failed: "This ran on its own: the bot's conversation couldn't start.",
  generation_churn: "This ran on its own: the bot's machine kept failing.",
  unknown: "This ran on its own, outside the bot's conversation.",
}
export const aloneLine = (why: Alone) => ALONE[why]

/** It ended without a word to the person: the event stays, with one faint line. */
export const isQuiet = (turn: Turn) => turn.skipped || (turn.quiet && !byPerson(turn))
export const quietLine = (turn: Turn) => (turn.skipped ? 'Skipped' : (turn.quietReason ?? 'Nothing to report.'))

export type ChatItem = { kind: 'run'; run: Run } | { kind: 'fold'; key: string; runs: Run[]; title: string; source: string }
/** The chat's runs, the oldest first. Quiet events of one trigger in a row are one line that opens. */
export function itemsOf(runs: readonly Run[]): ChatItem[] {
  const items: ChatItem[] = []
  const folds = (run: Run) => !!run.turn && run.turn.quiet && !run.turn.skipped && !byPerson(run.turn) && over(run)
  for (let at = 0; at < runs.length; ) {
    const run = runs[at]!
    let to = at + 1
    if (folds(run)) while (to < runs.length && folds(runs[to]!) && runs[to]!.turn!.source === run.turn!.source && runs[to]!.turn!.event === run.turn!.event) to++
    const { source } = run.turn ?? { source: '' }
    if (to - at > 1) items.push({ kind: 'fold', key: run.id, runs: runs.slice(at, to), source, title: `${to - at} quiet ${source === 'time' ? 'checks' : 'events'}` })
    else items.push({ kind: 'run', run })
    at = to
  }
  return items
}

export type QueueItem = { kind: 'run'; run: Run } | { kind: 'events'; run: Run; source: string; title: string }
/** What waits, in the order that Gateway takes it. The events of one trigger go together, so they are one row. */
export function queueOf(queued: readonly Run[]): QueueItem[] {
  const groups = new Map<string, Run[]>()
  const rows: QueueItem[] = []
  for (const run of [...queued].sort((a, b) => rankOf(a) - rankOf(b))) {
    if (rankOf(run) < 2) rows.push({ kind: 'run', run })
    else {
      const key = run.turn!.group ?? run.id
      groups.set(key, [...(groups.get(key) ?? []), run])
    }
  }
  for (const runs of groups.values()) {
    const merged = runs.reduce((sum, { turn }) => sum + turn!.merged, 0)
    const newest = runs.findLast(({ turn }) => turn!.title ?? turn!.event) ?? runs[0]!
    rows.push({ kind: 'events', run: runs[0]!, source: runs[0]!.turn!.source, title: eventTitle({ ...newest.turn!, merged }) || sourceName(runs[0]!.turn!.source) })
  }
  return rows
}

/** The first line of what the bot said in a turn. */
export function firstLine(events: readonly RunEvent[]): string | undefined {
  for (const { body } of events) {
    if (body?.kind !== 'text' || body.parent || typeof body.text !== 'string') continue
    const line = body.text.split('\n').map((one) => one.trim()).find((one) => one && !one.startsWith('OUTCOME:'))
    if (line) return line
  }
}

export interface Worker {
  session: string
  title?: string
  done: boolean
}
/** A session that the bot started is done once a turn says that it ended. */
export function workersOf(run: Run, runs: readonly Run[]): Worker[] {
  const ends = runs.flatMap(({ turn }) => (turn?.kind === 'worker_end' && turn.worker) || [])
  const own = run.sessions.filter(({ role }) => role === 'worker').map(({ id }) => ({ session: id, title: ends.find(({ session }) => session === id)?.title, done: ends.some(({ session }) => session === id) }))
  const end = run.turn?.kind === 'worker_end' ? run.turn.worker : undefined
  const listed = !!end && runs.some(({ sessions }) => sessions.some(({ id, role }) => role === 'worker' && id === end.session))
  return end && !listed ? [...own, { session: end.session, title: end.title, done: true }] : own
}

const UNDER_WAY = ['leased', 'sending', 'accepted', 'stopping']
/** Whether it has a conversation to forget, and nothing of it is under way. */
export const canStartFresh = (runs: readonly Run[], talk: Conversation | undefined) => !!talk?.session && !runs.some(({ turn }) => turn && UNDER_WAY.includes(turn.state))
/** Gateway stops only a turn that is on its way to the bot or with it. */
export const canStop = ({ state }: Turn) => state === 'sending' || state === 'accepted'
