// What the sidebar's find field keeps, and how the palette ranks. A port of crates/nexus-view-models/src/find.rs.

const words = (text: string) => text.toLowerCase().split(/\s+/).filter(Boolean)

/** Whether every word of `query` is inside one of `fields`, in any case. Nothing typed matches all. */
export function matches(query: string, fields: readonly string[]): boolean {
  const lower = fields.map((field) => field.toLowerCase())
  return words(query).every((word) => lower.some((field) => field.includes(word)))
}

/** How well `query` matches `text`: 1 exact, 0.9 prefix, 0.8 word start, 0.65 inside, 0.5 every word inside. */
export function score(text: string, query: string): number | undefined {
  const at = text.toLowerCase()
  const wanted = query.trim().toLowerCase()
  if (at === wanted) return 1
  if (at.startsWith(wanted)) return 0.9
  if (at.split(/[^\p{L}\p{N}]+/u).some((word) => word.startsWith(wanted))) return 0.8
  if (at.includes(wanted)) return 0.65
  return words(wanted).every((word) => at.includes(word)) ? 0.5 : undefined
}
