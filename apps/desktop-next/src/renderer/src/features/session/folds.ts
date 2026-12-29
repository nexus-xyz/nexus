import { type Card, transcriptEntries, type TranscriptRow } from '@shared/nexus-kit/protocol/steps'
import type { Row } from '@/models/sessions'
import { showHidden } from '@shared/links'
import { serviceCall, toolKind } from '@/lib/toolWords'
import { startedOf } from './subsessions'
import { writtenPage } from '@/lib/writtenPage'

// The transcript's lines from the shared rules of what folds (shared/nexus-kit/protocol/steps.ts). Added here: what a
// person opened, and the sub-agents that work side by side as one card.

/** One line of the transcript: a row, or what folds rows. */
export type Item =
  | { kind: 'row'; key: string; row: Row; depth: number }
  | { kind: 'head'; key: string; label: string; marks?: string; facts?: string; open: boolean; depth: number; failed: boolean }
  | { kind: 'earlier'; key: string; card: string; count: number; depth: number }
  /** Sub-agents that work side by side, as one card. */
  | { kind: 'agents'; key: string; rows: readonly Extract<Row, { kind: 'tool' }>[]; depth: number }

/** Folding makes new items each time. Two are the same when they show the same rows and words. */
export function sameItem(a: Item | undefined, b: Item | undefined): boolean {
  if (a === b) return true
  if (!a || !b) return false
  const [one, two] = [a, b] as unknown as Record<string, unknown>[]
  const keys = Object.keys(one!)
  return keys.length === Object.keys(two!).length && keys.every((key) => (key === 'rows' ? sameList(one![key] as unknown[], two![key] as unknown[]) : one![key] === two![key]))
}
const sameList = (a: readonly unknown[] | undefined, b: readonly unknown[] | undefined) => !!a && !!b && a.length === b.length && a.every((one, at) => one === b[at])

type ToolRow = Extract<Row, { kind: 'tool' }>

/** A row as the shared rules read it. */
function read(row: Row): TranscriptRow {
  if (row.kind === 'thinking') return { kind: 'thought' }
  if (row.kind === 'user' || row.kind === 'inbox') return { kind: 'message' }
  // A question that is over shows what was asked and answered. The shared rule hides the call: the card asks it.
  if (row.kind === 'tool' && row.name === 'AskUserQuestion' && row.state !== 'waiting' && (row.answer !== undefined || row.state !== 'running')) return { kind: 'other' }
  // The worktree's setup, a call that started a subsession and one that published a page have cards of their own.
  if (row.kind !== 'tool' || row.name === 'Setup' || startedOf(row) || writtenPage(row)) return { kind: 'other' }
  const marked = row.state === 'waiting' || row.state === 'denied' || !!row.images
  // Nexus's own terminal tool is a command.
  const tool = /^(mcp__nexus_app__)?terminal_run$/.test(row.name) ? 'Bash' : row.name
  return { kind: 'call', tool, failed: row.state === 'failed', marked }
}

/** Logos before a label. */
const MARKS = 3
const listOf = (names: string[]) => (names.length > MARKS ? [...names.slice(0, MARKS - 1), `${names.length - MARKS + 1} more`] : names).join(', ').replace(/, ([^,]*)$/, ' and $1')

/**
 * The shared rules count every call of a connector as a tool: "Used 4 tools". Here such calls are said by the service:
 * "Used Linear 3 times, used another tool". `marks`: the services, a line each, so that two of them compare as text.
 */
function saidOf(rows: readonly Row[], { label, rows: its }: { label: string; rows: readonly number[] }): { label: string; marks?: string } {
  const services = new Map<string, { service: string; calls: number }>()
  for (const at of its) {
    const row = rows[at]!
    const call = row.kind === 'tool' && toolKind(row.name) !== 'command' ? serviceCall(row.name, row.input) : undefined
    if (!call) continue
    const known = services.get(call.name)
    if (known) known.calls++
    else services.set(call.name, { service: call.service, calls: 1 })
  }
  if (!services.size) return { label, marks: undefined }
  const calls = [...services.values()].reduce((sum, one) => sum + one.calls, 0)
  const names = [...services.keys()]
  const said = label.replace(/used (?:a tool|(\d+) tools)/i, (was, all?: string) => {
    const others = Number(all ?? 1) - calls
    const times = names.length === 1 && calls > 1 ? ` ${calls} times` : ''
    return `${was.slice(0, 4)} ${listOf(names)}${times}${others > 0 ? `, used ${others === 1 ? 'another tool' : `${others} other tools`}` : ''}`
  })
  return { label: showHidden(said), marks: [...services.values()].slice(0, MARKS).map(({ service }) => service).join('\n') }
}

const isAgent = (row: Row | undefined): row is ToolRow => row?.kind === 'tool' && (row.name === 'Task' || row.name === 'Agent') && !startedOf(row)

/** `open`: the cards and folds the person opened; `all`: the cards whose earlier steps they asked for. */
export function fold(rows: readonly Row[], open: ReadonlySet<string>, all: ReadonlySet<string>, busy: boolean): Item[] {
  const items: Item[] = []
  const line = (at: number, depth: number) => items.push({ kind: 'row', key: rows[at]!.key, row: rows[at]!, depth })
  const card = (one: Card) => {
    const key = `card:${rows[one.rows[0]!]!.key}`
    const shown = open.has(key)
    items.push({ kind: 'head', key, ...saidOf(rows, one), facts: one.failed ? `${one.failed} failed` : undefined, failed: one.failed > 0, open: shown, depth: 0 })
    if (!shown) return
    const skip = all.has(key) ? undefined : one.earlier
    if (skip) items.push({ kind: 'earlier', key: `earlier:${key}`, card: key, count: skip.steps, depth: 1 })
    for (const part of one.parts.slice(skip?.parts ?? 0)) {
      if (typeof part === 'number') {
        line(part, 1)
        continue
      }
      const inner = `fold:${rows[part.rows[0]!]!.key}`
      const opened = open.has(inner)
      items.push({ kind: 'head', key: inner, ...saidOf(rows, part), facts: part.facts, failed: false, open: opened, depth: 1 })
      if (opened) for (const at of part.rows) line(at, 2)
    }
  }
  // Nothing runs: a last row of its own keeps the rules from showing the last step as the one that runs.
  const still = { kind: 'other' } as const
  let entries = transcriptEntries([...rows.map(read), ...(busy ? [] : [still])])
  // The step that runs is in the line under it all, which names it. A closed card counts what is done: not "Ran a command" of one that runs.
  const [end, last] = [rows.length - 1, rows.at(-1)]
  const its = busy && last?.kind === 'tool' && last.state === 'running' ? entries.find((one): one is Card => typeof one !== 'number' && one.rows.includes(end)) : undefined
  if (its && !open.has(`card:${rows[its.rows[0]!]!.key}`)) entries = transcriptEntries([...rows.slice(0, end).map(read), still]).filter((one) => one !== end)
  for (let n = 0; n < entries.length; n++) {
    const entry = entries[n]!
    if (typeof entry !== 'number') {
      card(entry)
      continue
    }
    if (entry >= rows.length) continue
    const agents: ToolRow[] = []
    for (let next: (typeof entries)[number] | undefined = entry; typeof next === 'number' && isAgent(rows[next]); next = entries[++n]) agents.push(rows[next] as ToolRow)
    if (agents.length) n--
    if (agents.length > 1) items.push({ kind: 'agents', key: `agents:${agents[0]!.key}`, rows: agents, depth: 0 })
    else line(entry, 0)
  }
  return items
}
