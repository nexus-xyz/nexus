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

function find(rows: readonly Row[]): string[] {
  const found = new Set<string>()
  const read = (rows: readonly Row[]) => {
    for (const row of rows.slice(-ROWS).reverse()) {
      if (found.size >= MOST) return
      if (row.kind === 'tool') read(row.children)
      const text = row.kind === 'text' ? row.text : row.kind === 'tool' ? `${JSON.stringify(row.input).slice(0, 4_000)}\n${row.output?.slice(-20_000) ?? ''}` : ''
      for (const [address] of [...text.matchAll(ADDRESS)].reverse()) if (found.size < MOST) found.add(clean(address))
    }
  }
  read(rows)
  return [...found]
}
