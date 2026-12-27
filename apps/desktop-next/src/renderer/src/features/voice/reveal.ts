// When each spoken word shows, so the caption reveals the answer with the voice. A word is a run of text between
// spaces. A port of crates/nexus-desktop-voice/src/reveal.rs.

/** One word's time in a sentence's audio, in seconds, as Gateway sends it. */
export interface WordTime {
  text?: string
  start: number
  end?: number
}

const wordsOf = (text: string) => text.match(/\S+/g) ?? []
export const wordCount = (text: string) => wordsOf(text).length

/** When each word starts, spread over `duration` seconds by its characters. */
export function spread(text: string, duration: number): number[] {
  const lengths = wordsOf(text).map((word) => [...word].length + 1)
  const total = lengths.reduce((sum, length) => sum + length, 0)
  let at = 0
  return lengths.map((length) => {
    const start = (Math.max(duration, 0) * at) / total
    at += length
    return start
  })
}

/** When each word starts, from Gateway's times. It may cut words in another way ("64.50" as two): each of ours takes the time at the same share of its list. */
export function timed(text: string, times: readonly WordTime[]): number[] | undefined {
  const ours = wordCount(text)
  if (times.length === 0 || ours === 0) return undefined
  return Array.from({ length: ours }, (_, at) => Math.max(times[Math.floor((at * times.length) / ours)]!.start, 0))
}

/** How many words have begun at `time` seconds. */
export function begun(starts: readonly number[], time: number): number {
  const at = starts.findIndex((start) => start > time)
  return at < 0 ? starts.length : at
}

/** Where the last of the first `words` words is in `text`: the one being said. */
export function currentWord(text: string, words: number): [from: number, to: number] {
  const at = words > 0 ? [...text.matchAll(/\S+/g)].slice(0, words).at(-1) : undefined
  return at ? [at.index, at.index + at[0].length] : [0, 0]
}

export const saidThrough = (text: string, words: number) => text.slice(0, currentWord(text, words)[1])

/** How many words begin at or before the character `at`: where a system voice says it is. */
export const wordsThrough = (text: string, at: number) => [...text.matchAll(/\S+/g)].filter(({ index }) => index <= at).length
