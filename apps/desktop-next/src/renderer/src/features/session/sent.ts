// The files of a sent message that are not pictures. The session saves them on its computer and writes their names
// and places under the words (nexus-workbench/src/attachments.rs). The transcript shows cards, not that note.

export interface SentFile {
  name: string
  path: string
}

const NOTE = "Attached files (on this session's computer):"
const LINE = /^- ("(?:[^"\\]|\\.)*"): ("(?:[^"\\]|\\.)*")$/

/** The words and the files of `text`. Anything that is not exactly the note stays words. */
export function splitSent(text: string): { text: string; files: SentFile[] } {
  const at = text.lastIndexOf(NOTE)
  const whole = { text, files: [] }
  if (at < 0 || (at > 0 && !text.slice(0, at).endsWith('\n\n'))) return whole
  const files: SentFile[] = []
  for (const line of text.slice(at + NOTE.length).split('\n').filter(Boolean)) {
    const match = LINE.exec(line)
    if (!match) return whole
    try {
      files.push({ name: JSON.parse(match[1]!) as string, path: JSON.parse(match[2]!) as string })
    } catch {
      return whole
    }
  }
  return files.length ? { text: text.slice(0, at).trimEnd(), files } : whole
}
