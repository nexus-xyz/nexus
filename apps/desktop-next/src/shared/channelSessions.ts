// Older Gateway lists can still contain work started by a room. Filter whole families
// before a personal list, search or activity feed sees a row, in any page order.
export interface Family {
  id: string
  parent?: string | null
  root?: string | null
  startedBy?: unknown
}

export function fromRoom(row: Family) {
  const by = row.startedBy
  return by === 'room' || (typeof by === 'object' && by !== null && 'kind' in by && by.kind === 'room')
}

export function roomSessions(rows: Iterable<Family>, known: ReadonlySet<string>) {
  const hidden = new Set(known)
  const children = new Map<string, string[]>()
  for (const row of rows) {
    if (fromRoom(row)) hidden.add(row.id)
    for (const ancestor of [row.parent, row.root]) {
      if (!ancestor || ancestor === row.id) continue
      const list = children.get(ancestor)
      if (list) list.push(row.id)
      else children.set(ancestor, [row.id])
    }
  }
  for (const id of hidden) for (const child of children.get(id) ?? []) hidden.add(child)
  return hidden
}
