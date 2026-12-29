import type { Row } from '@/models/sessions'
import type { NexusCard } from '@shared/nexus-agent/cards'
import { toolDetail } from '@/lib/toolWords'

/** The answer of the turn that ends at `key`, as Markdown. */
export function answerOf(rows: readonly Row[], key: string): string {
  const end = rows.findIndex((row) => row.key === key)
  const parts: string[] = []
  for (let at = end - 1; at >= 0 && rows[at]!.kind !== 'user'; at--) {
    const row = rows[at]!
    if (row.kind === 'text') parts.unshift(row.text)
  }
  return parts.join('\n\n')
}

/** Whether the turn that ends at `key` answered something. Each turn on the screen asks it on every draw, so it reads from the end. */
export function answered(rows: readonly Row[], key: string): boolean {
  for (let at = rows.findLastIndex((row) => row.key === key) - 1; at >= 0 && rows[at]!.kind !== 'user'; at--) if (rows[at]!.kind === 'text') return true
  return false
}

/** The message that started the turn that ends at `key`. */
export function questionOf(rows: readonly Row[], key: string): Extract<Row, { kind: 'user' }> | undefined {
  for (let at = rows.findIndex((row) => row.key === key) - 1; at >= 0; at--) {
    const row = rows[at]!
    if (row.kind === 'user') return row
  }
  return undefined
}

/** The end of the last turn before the message at `seq`: what a rewind can put the files back to. */
export function turnBefore(rows: readonly Row[], seq: number): number | undefined {
  return rows.reduce<number | undefined>((found, row) => (row.kind === 'end' && row.seq < seq ? row.seq : found), undefined)
}

/** The person's last message started work that Nexus had offered, and the last turn brought something of it. A turn that
 *  only started a session has nothing yet: that comes with a later one. */
export function offerGaveResult(rows: readonly Row[]): boolean {
  const at = rows.findLastIndex((row) => row.kind === 'user' && !row.from)
  const asked = rows[at]
  const end = rows.at(-1)
  // `completed`: how a turn of Nexus ends well.
  if (asked?.kind !== 'user' || end?.kind !== 'end' || end.status !== 'completed') return false
  if (!rows.slice(0, at).some((row) => row.kind === 'nexus' && row.card.type === 'offers' && row.card.offers.some(({ title }) => title === asked.text))) return false
  const turns = rows.slice(at + 1, -1)
  const last = turns.slice(turns.findLastIndex((row) => row.kind === 'end') + 1)
  return last.some((row) => row.kind === 'text') && !last.some((row) => row.kind === 'nexus' && row.card.type === 'session' && !ENDED.has(row.card.state))
}
const ENDED = new Set(['done', 'ready'])

export type Scope = 'all' | 'messages' | 'tools' | 'thinking'
export type Found = 'messages' | 'tools' | 'thinking'

/** The words of a card, for the search. */
export function cardText(card: NexusCard): string {
  if (card.type === 'write') return [card.write.summary, card.write.text, card.text].filter(Boolean).join('\n')
  if (card.type === 'remembered') return card.notes.map(({ text }) => text).join('\n')
  if (card.type === 'connect') return card.connects.map(({ label, line }) => `${label}: ${line}`).join('\n')
  if (card.type === 'session') return card.title
  if (card.type === 'seen') return card.seen.map(({ text }) => text).join('\n')
  if (card.type === 'offers') return card.offers.map(({ title, why, how }) => [title, why, how].filter(Boolean).join('\n')).join('\n')
  return card.type === 'replies' ? '' : card.text
}

/** What a row says, by the kind of saying. A sub-agent's work counts as its call. Other sessions' messages do not. */
function said(row: Row): [Found, string][] {
  if (row.kind === 'user') return row.from ? [] : [['messages', row.text]]
  if (row.kind === 'text') return [['messages', row.text]]
  if (row.kind === 'thinking') return [['thinking', row.text]]
  if (row.kind === 'note') return [['tools', [row.text, row.detail].filter(Boolean).join('\n')]]
  if (row.kind === 'call') return [['messages', row.done.join('\n')]]
  if (row.kind === 'nexus') return [['messages', cardText(row.card)]]
  if (row.kind !== 'tool') return []
  const own = [toolDetail(row.input), row.output].filter(Boolean).join('\n')
  return [['tools', own], ...row.children.flatMap(said).map(([, text]): [Found, string] => ['tools', text])]
}

/** Where `query` is said, newest last: the row's place, which match inside it, and what kind of saying it is. */
export function matchesIn(rows: readonly Row[], pattern: RegExp | undefined, scope: Scope = 'all'): { row: number; nth: number; kind: Found }[] {
  if (!pattern) return []
  return rows.flatMap((row, at) => {
    let nth = 0
    return said(row).flatMap(([kind, text]) => {
      if (scope !== 'all' && kind !== scope) return []
      const count = [...text.normalize('NFC').matchAll(pattern)].filter(([found]) => found).length
      return Array.from({ length: count }, () => ({ row: at, nth: nth++, kind }))
    })
  })
}

/** A turn ended stopped since the person's last message. */
export function stoppedShort(rows: readonly Row[]): boolean {
  for (let at = rows.length - 1; at >= 0; at--) {
    const row = rows[at]!
    if (row.kind === 'user' && !row.from) return false
    if (row.kind === 'end' && row.status === 'interrupted') return true
  }
  return false
}

/**
 * Nexus closed in the middle of the last turn, and nobody went on with it since. It can still go on by itself: the
 * lines that say so go then. Not for a computer that shut down, which is not Nexus closing.
 */
export function cutByClosing(rows: readonly Row[]): boolean {
  for (let at = rows.length - 1; at >= 0; at--) {
    const row = rows[at]!
    if (row.kind === 'note' && row.cut) return row.cut !== 'machineStop'
    if ((row.kind === 'user' && !row.from) || (row.kind === 'end' && row.status !== 'interrupted')) return false
  }
  return false
}

/** What an Interrupt left running, in words. Undefined: nothing. */
export function stillRunning(work: readonly { kind: string }[]): string | undefined {
  const agents = work.filter(({ kind }) => kind === 'agent').length
  const commands = work.filter(({ kind }) => kind === 'shell').length
  if (agents + commands === 0) return undefined
  const part = (n: number, one: string) => (n ? `${n} ${one}${n === 1 ? '' : 's'}` : '')
  return `${[part(agents, 'sub-agent'), part(commands, 'background command')].filter(Boolean).join(' and ')} ${agents + commands === 1 ? 'is' : 'are'} still running.`
}

/**
 * The engine logs a message when it is sent, also one that waits for the agent. While it is in the queue it shows
 * there alone, not in the conversation as if the agent had read it.
 */
export function withoutWaiting(rows: readonly Row[], queue: readonly { text: string }[]): readonly Row[] {
  if (queue.length === 0) return rows
  const hidden = new Set<Row>()
  for (const { text } of queue) {
    const row = rows.findLast((row) => row.kind === 'user' && row.midTurn && row.text === text && !hidden.has(row))
    if (row) hidden.add(row)
  }
  return hidden.size === 0 ? rows : rows.filter((row) => !hidden.has(row))
}
