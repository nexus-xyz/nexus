// What an opened tool call shows. A port of crates/nexus-session-types/src/tool_rows.rs.

const HALF = 2
/** Not worth folding away: a button in place of a line or two saves nothing. */
export const SPARE = 2

/** Output cut to its first two and its last two lines: a test run's verdict is at its end. */
export function previewOutput(text: string): { head: string; tail: string; more: number; total: number } {
  const lines = text.replace(/\n+$/, '').split('\n')
  const total = lines.length
  if (total <= HALF * 2 + SPARE) return { head: lines.join('\n'), tail: '', more: 0, total }
  return { head: lines.slice(0, HALF).join('\n'), tail: lines.slice(-HALF).join('\n'), more: total - HALF * 2, total }
}

export type DiffLine = { sign: ' ' | '-' | '+'; text: string }

/** An edit's lines: those both sides share at the start and the end once, the others removed, then added. */
export function diffRows(before: string, after: string): DiffLine[] {
  const removed = before === '' ? [] : before.split('\n')
  const added = after === '' ? [] : after.split('\n')
  let head = 0
  while (head < removed.length && head < added.length && removed[head] === added[head]) head++
  let tail = 0
  while (tail < removed.length - head && tail < added.length - head && removed[removed.length - 1 - tail] === added[added.length - 1 - tail]) tail++
  const line = (sign: DiffLine['sign']) => (text: string) => ({ sign, text })
  return [
    ...removed.slice(0, head).map(line(' ')),
    ...removed.slice(head, removed.length - tail).map(line('-')),
    ...added.slice(head, added.length - tail).map(line('+')),
    ...removed.slice(removed.length - tail).map(line(' ')),
  ]
}
