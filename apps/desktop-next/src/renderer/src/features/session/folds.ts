import { hiddenTool, transcriptEntries, type TranscriptRow } from '@shared/nexus-kit/protocol/steps'
import type { Row } from '@/models/sessions'
import { showHidden } from '@shared/links'
import { STEP } from '@shared/nexus-agent/words'
import { askedOf, isOwnCall, pictureOf, serviceCall, serviceNamed, serviceTarget, toolKind, toolTarget, toolWords } from '@/lib/toolWords'
import { startedOf } from './subsessions'
import { isBad } from './steps'
import { writtenPage } from '@/lib/writtenPage'

// The transcript's lines from the shared rules of what folds (shared/nexus-kit/protocol/steps.ts): the steps between two
// answers are one card. Added here: what its header says, which of its steps show, what a person opened, and the
// sub-agents that work side by side as one card.

/** What the agent did between two answers, as one card. */
export interface Steps {
  kind: 'steps'
  key: string
  rows: readonly StepRow[]
  /** "Explored 2 files, ran a command", or in its words while it goes on. */
  label: string
  /** What the calls went to, each once, a line each: `@Linear` a service, `command` a kind of work. */
  marks: string
  /** The agent is still at it. */
  live: boolean
  open: boolean
  /** The first of its rows that shows. Those before it are "12 earlier". */
  from: number
  failed: number
  /** One of them is news for the person. */
  bad: boolean
}
/** One line of the transcript: a row, or what holds rows. */
export type Item =
  | { kind: 'row'; key: string; row: Row }
  | Steps
  /** Sub-agents that work side by side, as one card. */
  | { kind: 'agents'; key: string; rows: readonly ToolRow[] }

/** Folding makes new items each time. Two are the same when they show the same rows and words. */
export function sameItem(a: Item | undefined, b: Item | undefined): boolean {
  if (a === b) return true
  if (!a || !b) return false
  const [one, two] = [a, b] as unknown as Record<string, unknown>[]
  const keys = Object.keys(one!)
  return keys.length === Object.keys(two!).length && keys.every((key) => (key === 'rows' ? sameList(one![key] as unknown[], two![key] as unknown[]) : one![key] === two![key]))
}
const sameList = (a: readonly unknown[] | undefined, b: readonly unknown[] | undefined) => !!a && !!b && a.length === b.length && a.every((one, at) => one === b[at])

export type ToolRow = Extract<Row, { kind: 'tool' }>
export type StepRow = ToolRow | Extract<Row, { kind: 'thinking' }>

/** What the person opened and closed, and the cards whose earlier steps they asked for. */
export interface Opened {
  open: ReadonlySet<string>
  shut: ReadonlySet<string>
  all: ReadonlySet<string>
}

/** Nexus's own terminal tool is a command. */
const nameOf = ({ name }: ToolRow) => (/^(mcp__nexus_app__)?terminal_run$/.test(name) ? 'Bash' : name)
/** A question that is over shows what was asked and answered. The shared rule hides the call: the card asks it. */
const isAnswered = (row: ToolRow) => row.name === 'AskUserQuestion' && row.state !== 'waiting' && (row.answer !== undefined || row.state !== 'running')

// The transcript folds again on each draw while a sub-agent streams, over every row. A row does not change, so what the
// rules read of it is kept with it.
const reads = new WeakMap<Row, TranscriptRow>()
function read(row: Row): TranscriptRow {
  const had = reads.get(row)
  if (had) return had
  const fresh = readRow(row)
  reads.set(row, fresh)
  return fresh
}

/** A row as the shared rules read it. */
function readRow(row: Row): TranscriptRow {
  if (row.kind === 'thinking') return { kind: 'thought' }
  if (row.kind === 'user' || row.kind === 'inbox') return { kind: 'message' }
  // The worktree's setup, a call that started a subsession and one that published a page have cards of their own.
  if (row.kind !== 'tool' || row.name === 'Setup' || isAnswered(row) || startedOf(row) || writtenPage(row)) return { kind: 'other' }
  return { kind: 'call', tool: nameOf(row) }
}

// ---- What the header says

interface About {
  mark: string
  service?: string
  own: boolean
}
const known = new WeakMap<ToolRow, About>()
function aboutOf(row: ToolRow): About {
  const had = known.get(row)
  if (had) return had
  const own = isOwnCall(row.name, row.input)
  // A step of Nexus says in its own words where it looks.
  const place = row.name === STEP ? serviceNamed(String(row.input.description ?? '')) : undefined
  const service = place ? { service: place, name: place } : own || toolKind(row.name) === 'command' ? undefined : serviceCall(row.name, row.input)
  const about = { mark: service ? `@${service.service}` : pictureOf(row.name, row.input), service: service?.name, own: own && toolKind(row.name) !== 'command' }
  known.set(row, about)
  return about
}

/** Marks before a label. A service says more than a kind of work. */
const MARKS = 4
function marksOf(calls: readonly About[]): string {
  const all = [...new Set(calls.map(({ mark }) => mark))]
  if (all.length <= MARKS) return all.join('\n')
  const kept = new Set([...all.filter((one) => one.startsWith('@')), ...all.filter((one) => !one.startsWith('@'))].slice(0, MARKS))
  return all.filter((one) => kept.has(one)).join('\n')
}

/** The shared rules' own words for what they count: "Explored 6 files, ran 2 commands". A thought beside them makes one call count too. */
function phrasesOf(tools: readonly string[]): string[] {
  if (!tools.length) return []
  const [card] = transcriptEntries([{ kind: 'thought' }, ...tools.map((tool): TranscriptRow => ({ kind: 'call', tool })), { kind: 'other' }])
  return typeof card === 'object' ? card.label.split(', ') : []
}

const NOW: Record<string, string> = { explored: 'exploring', ran: 'running', edited: 'editing', wrote: 'writing', searched: 'searching', fetched: 'fetching', updated: 'updating', used: 'using' }
const sentence = (words: string) => words.slice(0, 1).toUpperCase() + words.slice(1)
/** More parts than this are no longer read, and the marks say what they were. */
const PARTS = 3

/** What one call did, whole: "Read login.ts". */
const oneLabel = (row: ToolRow, live: boolean) => {
  const words = toolWords(row.name, row.input)
  const asked = askedOf(row.name, row.input)
  return `${row.state === 'failed' && isBad(row) ? words.failed : live ? words.now : row.state === 'done' || row.state === 'failed' ? words.done : words.verb} ${serviceCall(row.name, row.input) ? serviceTarget(asked) : toolTarget(asked)}`.trim()
}

function labelOf(rows: readonly StepRow[], live: boolean): string {
  const calls = rows.filter((row): row is ToolRow => row.kind === 'tool')
  if (live && calls.some(({ state }) => state === 'waiting')) return calls.some((row) => row.state === 'waiting' && toolKind(row.name) === 'question') ? 'Waiting for you' : 'Waiting for approval'
  if (!calls.length) return 'Thought'
  // While it goes on, its row says it, and the header only what is used.
  if (calls.length === 1 && !live) return showHidden(oneLabel(calls[0]!, live))
  // What Nexus does for itself is no part of the work, unless there was nothing else.
  const others = calls.filter((row) => !aboutOf(row).own)
  if (!others.length) {
    const did = [...new Set(calls.map((row) => toolWords(row.name, row.input)[live ? 'now' : 'done']))]
    return showHidden(sentence([did[0]!, ...did.slice(1, did.length > PARTS ? PARTS - 1 : PARTS).map((one) => one.slice(0, 1).toLowerCase() + one.slice(1)), ...(did.length > PARTS ? [`${did.length - PARTS + 1} more`] : [])].join(', ')))
  }
  const services = new Map<string, number>()
  for (const row of others) {
    const { service } = aboutOf(row)
    if (service) services.set(service, (services.get(service) ?? 0) + 1)
  }
  const did = phrasesOf(others.filter((row) => !aboutOf(row).service).map(nameOf)).map((one) => one.slice(0, 1).toLowerCase() + one.slice(1))
  // The shared rules draw a plan outside of a card, and have no words for one that is alone in it.
  if (!did.length && !services.size) return toolWords(others[0]!.name, others[0]!.input)[live ? 'now' : 'done']
  if (did.length + services.size > PARTS) return `${live ? 'Using' : 'Used'} ${others.length} tools`
  const names = [...services.keys()]
  if (names.length) did.push(`used ${names.join(', ').replace(/, ([^,]*)$/, ' and $1')}${names.length === 1 && services.get(names[0]!)! > 1 ? ` ${services.get(names[0]!)} times` : ''}`)
  return showHidden(sentence((live ? did.map((one) => one.replace(/^\w+/, (verb) => NOW[verb] ?? verb)) : did).join(', ')))
}

// ---- Which steps show

/** So many of a long card show: what the agent does now stays in view, and the answer under it too. */
const SHOWN = 8
/** One that runs or waits is never among those before. */
function firstShown(rows: readonly StepRow[]): number {
  const now = rows.findIndex((row) => row.kind === 'tool' && (row.state === 'running' || row.state === 'waiting'))
  const from = Math.max(0, Math.min(rows.length - SHOWN, now < 0 ? Infinity : now))
  // The line that brings back one step takes the room of that step.
  return from === 1 ? 0 : from
}

const isStep = (row: Row): row is StepRow => row.kind === 'thinking' || (row.kind === 'tool' && !isAnswered(row) && !startedOf(row) && !writtenPage(row))
const isAgent = (row: Row | undefined): row is ToolRow => row?.kind === 'tool' && (row.name === 'Task' || row.name === 'Agent') && !startedOf(row)

/** The card of `rows`. `live`: the agent has not gone on to something else. */
export function stepsOf(rows: readonly StepRow[], { open, shut, all }: Opened, live: boolean): Steps {
  const key = `card:${rows[0]!.key}`
  return {
    kind: 'steps', key, rows, live,
    ...said(rows, live),
    open: !shut.has(key) && (live || open.has(key)),
    from: all.has(key) ? 0 : firstShown(rows),
  }
}

/** What a card says of its rows. Folding again makes the same cards of the same rows, so it is kept by the card's first row. */
const cards = new WeakMap<StepRow, { rows: readonly StepRow[]; live: boolean; said: Pick<Steps, 'label' | 'marks' | 'failed' | 'bad'> }>()
function said(rows: readonly StepRow[], live: boolean): Pick<Steps, 'label' | 'marks' | 'failed' | 'bad'> {
  const had = cards.get(rows[0]!)
  if (had && had.live === live && sameList(had.rows, rows)) return had.said
  const calls = rows.filter((row): row is ToolRow => row.kind === 'tool')
  const fresh = {
    label: labelOf(rows, live),
    marks: marksOf((calls.every((row) => aboutOf(row).own) ? calls : calls.filter((row) => !aboutOf(row).own)).map(aboutOf)),
    failed: calls.filter(({ state }) => state === 'failed').length,
    bad: calls.some(isBad),
  }
  cards.set(rows[0]!, { rows, live, said: fresh })
  return fresh
}

export function fold(rows: readonly Row[], opened: Opened, busy: boolean): Item[] {
  const items: Item[] = []
  // Where the agent is: its last step that shows. A message sent while it works lands after that.
  const now = busy ? rows.findLastIndex((row) => row.kind !== 'user' && row.kind !== 'inbox' && !(row.kind === 'tool' && hiddenTool(row.name) && !isAnswered(row))) : -1
  const entries = transcriptEntries([...rows.map(read), { kind: 'other' }])
  for (let n = 0; n < entries.length; n++) {
    const entry = entries[n]!
    if (typeof entry !== 'number') {
      items.push(stepsOf(entry.rows.map((at) => rows[at] as StepRow), opened, entry.rows.includes(now)))
      continue
    }
    if (entry >= rows.length) continue
    const agents: ToolRow[] = []
    for (let next: (typeof entries)[number] | undefined = entry; typeof next === 'number' && isAgent(rows[next]); next = entries[++n]) agents.push(rows[next] as ToolRow)
    if (agents.length) n--
    const row = rows[entry]!
    if (agents.length > 1) items.push({ kind: 'agents', key: `agents:${agents[0]!.key}`, rows: agents })
    // A sub-agent alone is a card of its own (components/AgentCard.tsx), not a step under a line.
    else if (isStep(row) && !agents.length) items.push(stepsOf([row], opened, entry === now))
    else items.push({ kind: 'row', key: row.key, row })
  }
  return items
}

/** A thought that streams is the last step of the card before it, or begins one. */
export function withThoughts(items: Item[], thoughts: readonly StepRow[], opened: Opened): Item[] {
  const last = items.at(-1)
  return last?.kind === 'steps' && last.live ? [...items.slice(0, -1), stepsOf([...last.rows, ...thoughts], opened, true)] : [...items, stepsOf(thoughts, opened, true)]
}
