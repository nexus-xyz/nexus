// What the list keeps of a notebook that was left, so that it is laid out the same way when it is opened again.

/** The top of the row at `index`: the heights that were measured, and `estimate` for every other row. */
export function startOf(cells: readonly { key: string }[], measured: readonly { key: unknown; size: number }[], index: number, estimate: number) {
  const sizes = new Map(measured.map((row) => [row.key, row.size]))
  let top = 0
  for (let i = 0; i < index; i++) top += sizes.get(cells[i]!.key) ?? estimate
  return top
}
