// Quoting an answer in a message. A port of crates/nexus-session-types/src/cite.rs and
// crates/nexus-desktop-transcript/src/stacked_replies.rs.

export const QUOTE_MAX = 8_000

/** The passage as a Markdown quote. '' when there is nothing in it. */
export function quoteBlock(text: string): string {
  const lines = text.replace(/\r\n?/g, '\n').replace(/\u00a0/g, ' ').split('\n').map((line) => line.trimEnd())
  const out: string[] = []
  for (const line of lines) {
    if (line.trim()) out.push(`> ${line}`)
    else if (out.length && out.at(-1) !== '>') out.push('>')
  }
  while (out.at(-1) === '>') out.pop()
  return out.join('\n')
}

/** What the stacked replies and the typed text send: each passage quoted with its reply under it, then the text. */
export function withQuotes(replies: readonly { quote: string; text: string }[], draft: string): string {
  return [...replies.map(({ quote, text }) => [quoteBlock(quote), text.trim()].filter(Boolean).join('\n\n')), draft.trim()].filter(Boolean).join('\n\n')
}

/** A sent message cut into what it quotes and what it says, in order. A fenced code block is never a quote. */
export function segments(text: string): { quote: boolean; text: string }[] {
  const out: { quote: boolean; lines: string[] }[] = []
  let fenced = false
  for (const line of text.split('\n')) {
    const trimmed = line.trimStart()
    if (trimmed.startsWith('```') || trimmed.startsWith('~~~')) fenced = !fenced
    const quote = !fenced && trimmed.startsWith('>')
    const body = quote ? trimmed.replace(/^> ?/, '') : line
    const last = out.at(-1)
    if (last?.quote === quote) last.lines.push(body)
    else out.push({ quote, lines: [body] })
  }
  return out.map(({ quote, lines }) => ({ quote, text: lines.join('\n').replace(/^\n+/, '').trimEnd() })).filter((part) => part.text.trim())
}
