// What the call says and keeps: an answer's Markdown as sentences to say, and the echo filter. A port of
// crates/nexus-desktop-voice/src/spoken.rs, with a reader of its own for the little Markdown that a voice needs.

/** A sentence ends with its mark: one is added when it has none. */
export function sentence(text: string): string {
  const said = text.trim()
  return !said || /[.!?:;…]$/.test(said) ? said : `${said}.`
}

export function clip(text: string, max: number): string {
  const chars = [...text]
  return chars.length > max ? `${chars.slice(0, max - 1).join('').trimEnd()}…` : text
}

/** A line's words: a link by its label, a picture by its description, code and maths as written. */
function inline(text: string): string {
  const kept: string[] = []
  const keep = (words: string) => `\u0000${kept.push(words) - 1}\u0000`
  return text
    .replace(/(`+)(.+?)\1(?!`)/g, (_, _ticks, code: string) => keep(code.trim()))
    .replace(/\$([^\s$](?:[^$]*[^\s$])?)\$(?!\d)/g, (_, math: string) => keep(math))
    .replace(/\\([!-/:-@[-`{-~])/g, (_, char: string) => keep(char))
    .replace(/\[\^[^\]\s]+\]/g, '')
    .replace(/!\[([^\]]*)\](?:\([^)\s]*(?:\s+"[^"]*")?\)|\[[^\]]*\])/g, '$1')
    .replace(/\[([^\]]+)\](?:\((?:[^()\s]|\([^()]*\))*(?:\s+"[^"]*")?\)|\[[^\]]*\])/g, '$1')
    .replace(/<((?:https?:\/\/|mailto:)[^>\s]+)>/g, '$1')
    .replace(/<\/?[a-zA-Z][^<>]*>/g, '')
    .replace(/(\*\*|__|~~)(?=\S)(.+?)(?<=\S)\1/g, '$2')
    .replace(/\*(?=\S)([^*]+?)(?<=\S)\*/g, '$1')
    .replace(/(?<![\p{L}\p{N}])_(?=\S)([^_]+?)(?<=\S)_(?![\p{L}\p{N}])/gu, '$1')
    // eslint-disable-next-line no-control-regex
    .replace(/\u0000(\d+)\u0000/g, (_, at: string) => kept[Number(at)]!)
}

/**
 * An answer's Markdown as words to say: prose and list items as sentences. Code, maths and tables are not read out: the
 * voice says that they are in `place`.
 */
export function spokenText(source: string, place: string): string {
  const said: string[] = []
  let prose: string[] = []
  const flush = () => {
    if (prose.length) said.push(sentence(inline(prose.join(' '))))
    prose = []
  }
  const lines = source.split('\n')
  for (let at = 0; at < lines.length; at++) {
    // A quote's marks say nothing.
    const line = lines[at]!.replace(/^(\s*>\s?)+/, '').trim()
    const fence = /^(```+|~~~+|\$\$)/.exec(line)?.[1]
    if (fence) {
      flush()
      const maths = fence === '$$'
      const ends = (one: string) => (maths ? one.endsWith('$$') : one.startsWith(fence))
      if (!(maths && line.length > 2 && ends(line))) do at++
      while (at < lines.length && !ends(lines[at]!.trim()))
      said.push(`The ${maths ? 'formula' : 'code'} is in the ${place}.`)
    } else if (line.startsWith('|')) {
      flush()
      while (lines[at + 1]?.trim().startsWith('|')) at++
      said.push(`The table is in the ${place}.`)
    } else if (!line || /^([-*_])(\s*\1){2,}$/.test(line) || /^\[[^\]]+\]:\s/.test(line)) flush()
    else if (/^#{1,6}\s/.test(line)) {
      flush()
      said.push(sentence(inline(line.replace(/^#+\s+|\s+#+$/g, ''))))
    } else {
      const item = /^(?:[-*+]|\d{1,9}[.)])\s+(?:\[[ xX]\]\s+)?(.*)$/.exec(line)
      if (item) flush()
      prose.push(item ? item[1]! : line)
    }
  }
  flush()
  return said.filter(Boolean).join(' ')
}

// ---- Nexus's own voice, back through the microphone

const tokens = (text: string) => text.toLowerCase().split(/[^\p{L}\p{N}']+/u).filter(Boolean)

/**
 * Whether words heard while Nexus speaks are only its own voice: most of them are in what it says. Two words or fewer
 * count as echo too, so a cough does not stop Nexus.
 */
export function isEcho(heard: string, saying: string): boolean {
  const said = tokens(heard)
  if (said.length <= 2) return true
  const voice = new Set(tokens(saying))
  return said.filter((word) => voice.has(word)).length / said.length >= 0.6
}

/**
 * Whether words heard just after Nexus stopped repeat what it said. Stricter than `isEcho`, since the person may answer
 * at once: half the neighbouring pairs must be pairs of the answer, and a single word must be in it.
 */
export function repeats(heard: string, answer: string): boolean {
  const [said, voice] = [tokens(heard), tokens(answer)]
  if (said.length === 0) return false
  if (said.length === 1) return voice.includes(said[0]!)
  const pairsOf = (words: string[]) => words.slice(1).map((word, at) => `${words[at]!} ${word}`)
  const ours = new Set(pairsOf(voice))
  return pairsOf(said).filter((pair) => ours.has(pair)).length / (said.length - 1) >= 0.5
}
