// Which section a session's row is in. A linked session goes where the one that started it goes.
// A port of crates/nexus-view-models/src/sections.rs.

/**
 * `filed` names the section the person put a session in. `parents` holds only listed parents, `known` every known one.
 * The family's listed top decides, unless one above it that is not listed is in a section: then the highest such one.
 */
export function sectionOf(
  filed: (id: string) => string | undefined,
  parents: ReadonlyMap<string, string>,
  known: ReadonlyMap<string, string>,
  id: string,
): string | undefined {
  // The bounds stop a loop in a broken list.
  let top = id
  for (let left = parents.size; left >= 0 && parents.has(top); left--) top = parents.get(top)!
  let above: string | undefined
  let at = top
  for (let left = known.size; left >= 0 && known.has(at); left--) {
    at = known.get(at)!
    above = filed(at) ?? above
  }
  return above ?? filed(top)
}
