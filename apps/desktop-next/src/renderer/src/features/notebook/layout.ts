// What the list keeps of a notebook that was left, so that it is laid out the same way when it is opened again.
import type { VirtualItem } from '@tanstack/react-virtual'

/** Writes `key`, and forgets what was written longest ago once there are more than `limit`. */
export function put<V>(map: Map<string, V>, key: string, value: V, limit: number) {
  map.delete(key)
  map.set(key, value)
  if (map.size > limit) map.delete(map.keys().next().value!)
}

/** The measured rows, of one version of a file and at one width. */
export interface Left {
  version: string
  width: number
  rows: VirtualItem[]
}

// A notebook has thousands of rows, and a session can open any number of notebooks.
const NOTEBOOKS = 8
const notebooks = new Map<string, Left>()

/** Undefined forgets what was kept. */
export function keepRows(id: string, left: Left | undefined) {
  if (left) put(notebooks, id, left, NOTEBOOKS)
  else notebooks.delete(id)
}

/** The rows that were left, if they still have these heights. */
export function rowsLeft(id: string, version: string | undefined, width: number) {
  const left = notebooks.get(id)
  if (left && left.version === version && left.width === width) return left.rows
}

/** Where to open: `into` the row at `index`. A row that was not measured has the height `estimate`. */
export function openAt(cells: readonly { key: string }[], measured: readonly { key: unknown; size: number }[], index: number, into: number, estimate: number) {
  const sizes = new Map(measured.map((row) => [row.key, row.size]))
  let top = 0
  for (let i = 0; i < index; i++) top += sizes.get(cells[i]!.key) ?? estimate
  // Far into a row that has only an estimate is past its end. The list would not draw it, and never learn its height.
  return sizes.has(cells[index]!.key) ? top + into : top
}
