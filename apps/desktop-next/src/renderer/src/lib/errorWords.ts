// An error of the engine or a server, in words for a person. Where its own words are for engineers (an address, a
// system error, the engine's inner parts), one plain sentence stands for them and they wait behind "Show details".

export interface Plain {
  words: string
  /** The raw words, without secrets. */
  details?: string
}

const NO_LINE = /tools' key|error sending request|tcp connect error|dns error|failed to lookup|connection (refused|reset|closed|error)|network is unreachable|fetch failed|timed out|\bE(CONN\w+|NOTFOUND|TIMEDOUT|AI_AGAIN)\b/i
const INNARDS = /os error \d+|https?:\/\/|panicked|\{\s*"|\b\w+::\w+|\berrno\b|tools[' ]key/i

/** Keys, tokens, passwords and what an address carries besides its place. */
export const scrub = (text: string): string =>
  text
    .replace(/\/\/[^/\s:@]+:[^/\s@]+@/g, '//[hidden]@')
    .replace(/\?[^\s'")\]]*=[^\s'")\]]*/g, '?[hidden]')
    .replace(/\b(Bearer)\s+[\w.~+/=-]+/gi, '$1 [hidden]')
    .replace(/\b((?:api[_-]?key|token|secret|password)["']?\s*[:=]\s*["']?)[^\s"',}]+/gi, '$1[hidden]')
    .replace(/\b(?:sk|nx|ghp|gho|xox[abp])[-_][\w-]{8,}/g, '[hidden]')
    .replace(/\b(?=[\w.-]*\d)[\w-]{32,}(\.[\w-]+)*/g, '[hidden]')

export function plainError(raw: string): Plain {
  const nexus = /nexus|gateway/i.test(raw)
  if (NO_LINE.test(raw) && (nexus || INNARDS.test(raw))) return { words: nexus ? "Couldn't reach Nexus. Check your connection, then try again." : "Couldn't connect. Check your connection, then try again.", details: scrub(raw) }
  if (INNARDS.test(raw)) return { words: 'Something went wrong. Try again.', details: scrub(raw) }
  return { words: scrub(raw) }
}
