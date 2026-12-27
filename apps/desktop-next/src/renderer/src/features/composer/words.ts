// What is being typed at the caret: a `/command` at the start, or an `@mention` anywhere.

export interface Word {
  kind: '/' | '@'
  /** What follows the sign, up to the caret. */
  query: string
  from: number
  to: number
}

export function wordAt(text: string, caret: number): Word | undefined {
  const head = text.slice(0, caret)
  const slash = /^\/([\w:-]*)$/.exec(head)
  if (slash) return { kind: '/', query: slash[1]!, from: 0, to: caret }
  const at = /(?:^|\s)@([\p{L}\p{N}_./-]*)$/u.exec(head)
  return at ? { kind: '@', query: at[1]!, from: caret - at[1]!.length - 1, to: caret } : undefined
}

/** A command to Nexus that says nothing without words after it (src/shared/nexus-agent/context.ts). */
export const needsWords = (text: string) => /^\/(watch|remember|web|handoff)$/.test(text.trim())

/** The text with the word replaced by `insert` and a space, and where the caret goes. */
export function complete(text: string, word: Word, insert: string, space = true): { text: string; caret: number } {
  if (!space) return { text: `${text.slice(0, word.from)}${insert}${text.slice(word.to)}`, caret: word.from + insert.length }
  const after = text.slice(word.to).replace(/^ /, '')
  return { text: `${text.slice(0, word.from)}${insert} ${after}`, caret: word.from + insert.length + 1 }
}

/** The folders on the way to `paths` that hold `query`: the shortest first, as `src/auth/`. */
export function foldersOf(paths: readonly string[], query: string, most = 3): string[] {
  const all = new Set<string>()
  for (const path of paths) for (let at = path.indexOf('/'); at > 0; at = path.indexOf('/', at + 1)) all.add(path.slice(0, at + 1))
  return [...all].filter((folder) => folder.toLowerCase().includes(query)).sort((a, b) => a.length - b.length || (a < b ? -1 : 1)).slice(0, most)
}

// ---- Up and Down through what the person sent before

export interface Recall {
  /** Place in the history, from the newest at 0. -1: the person's own text. */
  at: number
  /** What the field had before the first Up. */
  own: string
}

/** `back`: Up. Answers the text to show, or undefined to let the key move the caret. */
export function recall(history: readonly string[], now: Recall, text: string, back: boolean): { recall: Recall; text: string } | undefined {
  const at = now.at + (back ? 1 : -1)
  if (at < -1 || at >= history.length) return undefined
  const own = now.at === -1 ? text : now.own
  return { recall: { at, own }, text: at === -1 ? own : history[history.length - 1 - at]! }
}
