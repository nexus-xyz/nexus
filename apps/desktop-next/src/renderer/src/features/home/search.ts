/** What matches every word of a search: names that start with it first, then the order they came in. */
export function matching<T>(all: readonly T[], search: string, textOf: (one: T) => string): T[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return [...all]
  const found = all.filter((one) => words.every((word) => textOf(one).toLowerCase().includes(word)))
  const first = (one: T) => (textOf(one).toLowerCase().startsWith(words[0]!) ? 0 : 1)
  return found.sort((a, b) => first(a) - first(b))
}
