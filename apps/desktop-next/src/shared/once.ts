/** Puts tables together. A name that two of them have is a mistake: the second would replace the first in silence. */
export function mergeOnce<T extends object>(tables: Iterable<object>): T {
  const all: Record<string, unknown> = {}
  for (const table of tables) {
    for (const [name, value] of Object.entries(table ?? {})) {
      if (name in all) throw new Error(`Two things are registered as "${name}".`)
      all[name] = value
    }
  }
  return all as T
}
