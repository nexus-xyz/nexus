// The rules for a SKILL.md's text, as GPUI has them (crates/nexus-desktop-pages/src/skills_model.rs).

export const MAX_BYTES = 1024 * 1024
export const TOO_BIG = 'A SKILL.md is at most 1 MiB of UTF-8 text.'
const size = (text: string) => new TextEncoder().encode(text).length

export function invalid(text: string, initial: string): string {
  if (!text.trim()) return 'Write the SKILL.md first.'
  if (text === initial) return 'Change the text first.'
  return size(text) > MAX_BYTES ? TOO_BIG : ''
}

const MIXED = 'This file mixes Windows and Unix line endings. Export it, make them the same, then import it again.'

/** A text box keeps only "\n": a file that used "\r\n" everywhere gets it back, and so does its byte-order mark. */
export function edited(typed: string, initial: string): { text: string } | { error: string } {
  const crlf = initial.includes('\r\n') && !/[\r\n]/.test(initial.replaceAll('\r\n', ''))
  if (initial.includes('\r') && !crlf) return { error: MIXED }
  const plain = typed.replace(/\r\n?/g, '\n')
  const text = crlf ? plain.replaceAll('\n', '\r\n') : plain
  return { text: initial.startsWith('\uFEFF') && !text.startsWith('\uFEFF') ? `\uFEFF${text}` : text }
}

/** An imported file's text, or why it can't be one. The byte-order mark stays. */
export function decode(bytes: Uint8Array): { text: string } | { error: string } {
  if (bytes.length > MAX_BYTES) return { error: TOO_BIG }
  try {
    return { text: new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes) }
  } catch {
    return { error: "This file isn't UTF-8. Save it as UTF-8 and pick it again." }
  }
}
