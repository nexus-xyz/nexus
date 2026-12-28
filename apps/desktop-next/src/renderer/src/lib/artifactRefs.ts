// The artifacts a message refers to, written as a block of lines at its end. The message box and the transcript show
// them as chips; the words sent are the text as it is. A port of crates/nexus-desktop-services/src/artifact_refs.rs.

const HEADER = 'Referenced Nexus artifacts:'
const LINE = /^- (.+) · [^·]+ · (?:page|share|chat) (\S+) · (latest|v\d+[^·]*) · (\S+)$/

export interface Ref {
  id: string
  title: string
  version: string
  line: string
}

export interface Split {
  /** The person's own words. */
  body: string
  /** The block's second line, when it has one. */
  hint?: string
  refs: Ref[]
}

/** The words and the references of `text`. A text without a whole block is all words. */
export function splitRefs(text: string): Split {
  const whole = { body: text, refs: [] }
  const at = text.startsWith(HEADER) ? 0 : text.lastIndexOf(`\n\n${HEADER}`)
  if (at < 0) return whole
  // The header's own line ends first; then the hint, if any.
  const lines = text.slice(at === 0 ? 0 : at + 2).split('\n').slice(1)
  const hint = lines[0]?.startsWith('(') ? lines.shift() : undefined
  const refs: Ref[] = []
  let used = 0
  for (; used < lines.length && lines[used]!.trim(); used++) {
    const found = LINE.exec(lines[used]!)
    if (!found) return whole
    refs.push({ id: found[2]!, title: found[1]!, version: found[3]!, line: lines[used]! })
  }
  if (!refs.length) return whole
  const tail = lines.slice(used).join('\n').trim()
  const body = text.slice(0, at)
  return { body: tail ? [body, tail].filter(Boolean).join('\n\n') : body, hint, refs }
}

/** `body` with the block of `refs` at its end. */
export function joinRefs({ body, hint, refs }: Split): string {
  if (!refs.length) return body
  const block = [HEADER, ...(hint ? [hint] : []), ...refs.map((one) => one.line)].join('\n')
  return body ? `${body}\n\n${block}` : block
}

/** `draft` with the references of `block` too: one block, each artifact once. */
export function addRefs(draft: string, block: string): string {
  const had = splitRefs(draft)
  const more = splitRefs(block)
  const known = new Set(had.refs.map((one) => one.id))
  return joinRefs({ body: had.body, hint: more.hint ?? had.hint, refs: [...had.refs, ...more.refs.filter((one) => !known.has(one.id))] })
}
