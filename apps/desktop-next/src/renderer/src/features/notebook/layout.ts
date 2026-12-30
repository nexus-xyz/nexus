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

export function rowsLeft(id: string, version: string | undefined) {
  const left = notebooks.get(id)
  if (left && left.version === version) return left
}

/** The top of the row at `index`: the heights that were measured, and `estimate` for every other row. */
export function startOf(cells: readonly { key: string }[], measured: readonly { key: unknown; size: number }[], index: number, estimate: number) {
  const sizes = new Map(measured.map((row) => [row.key, row.size]))
  let top = 0
  for (let i = 0; i < index; i++) top += sizes.get(cells[i]!.key) ?? estimate
  return top
}
