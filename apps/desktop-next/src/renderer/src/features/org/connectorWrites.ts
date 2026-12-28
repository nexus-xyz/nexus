import { resourceOf } from '@/features/connector-actions'
import type { Ability, ChatWrite } from '@shared/rest/connections'

// What Nexus may change with one connector: how the choices are grouped, and what a choice saves. The rules
// are GPUI's (connectors/write_groups.rs, policy.rs). Only exact ids go to Gateway.

const capital = (text: string) => text.replace(/^./, (first) => first.toUpperCase())

export interface WriteGroup {
  name: string
  writes: Ability[]
}
/** The changes that are listed now, by what they are about. The largest group is first. */
export function writeGroups(connector: string, abilities: readonly Ability[]): WriteGroup[] {
  const groups = new Map<string, Ability[]>()
  for (const one of abilities.filter((a) => a.changes)) {
    const name = resourceOf(connector, one.id)
    groups.set(name, [...(groups.get(name) ?? []), one])
  }
  return [...groups].map(([name, writes]) => ({ name: capital(name), writes })).sort((a, b) => b.writes.length - a.writes.length || a.name.localeCompare(b.name))
}

/** What was allowed before and is on no list now. It can be taken away, and not given. */
export const unlisted = (connector: string, saved: readonly ChatWrite[], abilities: readonly Ability[]) =>
  saved.filter((w) => w.connector === connector && !abilities.some((a) => a.changes && a.id === w.operation)).map((w) => w.operation)

/** What a choice changes, and the whole list to save. Only what is listed now can be added; other connectors stay. */
export function choose(connector: string, saved: readonly ChatWrite[], picked: ReadonlySet<string>, abilities: readonly Ability[]) {
  const was = new Set(saved.filter((w) => w.connector === connector).map((w) => w.operation))
  const added = abilities.filter((a) => a.changes && picked.has(a.id) && !was.has(a.id)).map((a) => a.id)
  const removed = [...was].filter((id) => !picked.has(id))
  const writes = [...saved.filter((w) => w.connector !== connector || picked.has(w.operation)), ...added.map((operation) => ({ connector, operation }))]
  return { added, removed, writes }
}
