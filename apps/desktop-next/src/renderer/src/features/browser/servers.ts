import type { Row } from '@/models/sessions'

const ADDRESS = /https?:\/\/(?:localhost|127\.0\.0\.1|0\.0\.0\.0)(?![\w.-])(?::\d{1,5})?(?:\/[^\s<>"'`)\]}|\\]*)?/gi
/** Rows from the end that are read: a server that matters was started lately. */
const ROWS = 200
const MOST = 8

/** The addresses of this computer in a text, newest last as they are written. */
export const addressesIn = (text: string) => [...new Set([...text.matchAll(ADDRESS)].map(([address]) => clean(address)))]

const clean = (address: string) => address.replace(/[.,;:!?*_~]+$/, '').replace(/^(https?:\/\/)(?:0\.0\.0\.0|127\.0\.0\.1)/i, '$1localhost').replace(/\/$/, '')

/** The servers on this computer that the agent and its tools named, newest first. What the person wrote does not count. */
export function serversIn(rows: readonly Row[]): string[] {
  let known = read.get(rows)
  if (!known) read.set(rows, (known = find(rows)))
  return known
}
/** A selector asks on every token, and reading 200 rows takes a while. */
const read = new WeakMap<readonly Row[], string[]>()
/**
 * While a sub-agent writes, each draw makes a new array of the same rows (models/sessions/live.ts), so `read` misses.
 * A row keeps its object while it says the same, so what it names is kept per row. Its children are not in it.
 */
const named = new WeakMap<Row, string[]>()
/** The tool row that holds a writing sub-agent is a new object on each draw, with the same input. */
const inputs = new WeakMap<object, string>()

function find(rows: readonly Row[]): string[] {
  const found = new Set<string>()
  const read = (rows: readonly Row[]) => {
    for (const row of rows.slice(-ROWS).reverse()) {
      if (found.size >= MOST) return
      if (row.kind === 'tool') read(row.children)
      for (const address of namedIn(row)) if (found.size < MOST) found.add(address)
    }
  }
  read(rows)
  return [...found]
}

/** The addresses in a row's own text, newest first. */
function namedIn(row: Row): string[] {
  let addresses = named.get(row)
  if (!addresses) {
    const text = row.kind === 'text' ? row.text : row.kind === 'tool' ? `${inputOf(row.input)}\n${row.output?.slice(-20_000) ?? ''}` : ''
    named.set(row, (addresses = [...text.matchAll(ADDRESS)].reverse().map(([address]) => clean(address))))
  }
  return addresses
}

function inputOf(input: Record<string, unknown>): string {
  let text = inputs.get(input)
  if (text === undefined) inputs.set(input, (text = JSON.stringify(input).slice(0, 4_000)))
  return text
}
