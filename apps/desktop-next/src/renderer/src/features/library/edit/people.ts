/** Somebody else who edits the page now: what their app says of them, looked at. */
export interface Person {
  id: number
  name: string
  color: string
}
/** `of`: what else a format says of them. */
export function peopleIn<More extends object>(states: ReadonlyMap<number, Record<string, unknown>>, mine: ReadonlySet<number>, of: (state: Record<string, unknown>) => More): (Person & More)[] {
  return [...states].flatMap(([id, state]) => {
    const { name, color } = (state.user ?? {}) as { name?: unknown; color?: unknown }
    if (mine.has(id) || typeof color !== 'string' || !/^#[0-9a-f]{6}$/i.test(color)) return []
    return [{ id, name: String(name || 'Someone').slice(0, 80), color, ...of(state) }]
  })
}
