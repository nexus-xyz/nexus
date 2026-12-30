import { readable } from './text'

export interface Mention {
  at: number
  actor: string
  name: string
}

/** Positions in a textarea are UTF-16 offsets. Keep a selection only if the edit spared its whole handle. */
export function shifted(before: string, after: string, spans: readonly Mention[]): Mention[] {
  if (!spans.length || !after) return []
  let prefix = 0
  let suffix = 0
  const shortest = Math.min(before.length, after.length)
  while (prefix < shortest && before[prefix] === after[prefix]) prefix++
  while (prefix + suffix < shortest && before[before.length - suffix - 1] === after[after.length - suffix - 1]) suffix++
  return spans.flatMap((span) => {
    const { at, name } = span
    if (before.slice(at, at + name.length) !== name) return []
    if (at + name.length <= prefix) return [span]
    if (at >= before.length - suffix) return [{ ...span, at: at + after.length - before.length }]
    return []
  })
}

/** Only selections identify a person. Two people can have the same display name. */
export function stored(text: string, spans: readonly Mention[]) {
  const ignored = [...text.matchAll(/```[\s\S]*?(?:```|(?![\s\S]))|~~~[\s\S]*?(?:~~~|(?![\s\S]))|`[^`\n]*`|^(?: {0,3}>| {4}|\t).*$/gm)]
  let result = text
  for (const { at, actor, name } of [...spans].sort((a, b) => b.at - a.at)) {
    if (!/^(?:nexus|slack):user:[^\s\]]+$/.test(actor) || !name.startsWith('@') || text.slice(at, at + name.length) !== name) continue
    if (at && /[\p{L}\p{N}_@.\\-]/u.test(text[at - 1]!)) continue
    if (/^[\p{L}\p{N}_@-]/u.test(text.slice(at + name.length))) continue
    if (ignored.some((item) => at >= item.index && at < item.index + item[0].length)) continue
    result = result.slice(0, at) + `@[${actor}]` + result.slice(at + name.length)
  }
  return result
}

export function editable(text: string, handle: (actor: string) => string | undefined) {
  let delta = 0
  const mentions: Mention[] = []
  const words = readable(text, handle, (name, actor, offset) => {
    mentions.push({ at: offset + delta, name, actor })
    delta += name.length - actor.length - 3
    return name
  })
  return { words, mentions }
}
