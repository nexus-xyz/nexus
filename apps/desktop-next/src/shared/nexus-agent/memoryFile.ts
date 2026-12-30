import { memoryOf, type MemoryView, type Note } from './settings'
import { KINDS, noteLines } from './memoryImport'

// The export of what Nexus remembers: `nexus-memory.zip`, with a Markdown file for each kind and `memory.json`, as the
// desktop app writes and reads it (crates/nexus-assistant/src/agent_memory.rs). Its files are stored, not compressed.

const PLACES: Record<string, string> = { slack: 'Slack', telegram: 'Telegram', api: 'Nexus', nexus: 'Nexus', discord: 'Discord' }
export const placeName = (slug: string | undefined) => (slug ? PLACES[slug] : undefined)
const ORIGINS: Record<string, string> = { chatgpt: 'ChatGPT', claude: 'Claude', gemini: 'Gemini', assistant: 'another assistant', file: 'a file', nexus: 'a Nexus export' }
export const originName = (from: string | undefined) => ORIGINS[from ?? ''] ?? 'another source'

/** Where a note came from, in words. */
export function sourceText({ source }: Pick<Note, 'source'>): string | undefined {
  if (!source) return undefined
  if (source.kind === 'added') return 'You added it'
  if (source.kind === 'imported') return `Imported from ${originName(source.from)}`
  const place = placeName(source.surface)
  return `${source.kind === 'told' ? 'You said it' : 'From a conversation'}${place ? ` in ${place}` : ''}`
}
export const audienceText = ({ audience, platform }: Pick<Note, 'audience' | 'platform'>) => (audience === 'channel' ? `${placeName(platform) ?? 'A'} channel` : 'DM')

const day = (at: string) => at.slice(0, 10)
export function markdownFiles(notes: readonly Note[]): { name: string; text: string }[] {
  const files = KINDS.flatMap(({ value, label }) => {
    const mine = notes.filter((note) => (KINDS.find((one) => one.value === note.kind)?.value ?? 'notes') === value)
    if (!mine.length) return []
    const lines = mine.flatMap((note) => noteLines(note.text).map((line) => `- ${line} (${[audienceText(note), sourceText(note), day(note.createdAt), note.editedAt && `edited ${day(note.editedAt)}`].filter(Boolean).join(' · ')})`))
    return [{ name: `${value}.md`, text: `# ${label}\n\n${lines.join('\n')}\n` }]
  })
  return files.length ? files : [{ name: 'notes.md', text: '# Notes\n\nNexus keeps no notes about you.\n' }]
}

export function exportZip(view: MemoryView, organization: string, at: Date): Uint8Array {
  const json = { organization, exportedAt: at.toISOString(), notes: view.notes, ...(view.paused !== undefined && { learning: { paused: view.paused } }), ...(view.controls && { controls: true }) }
  return zip([...markdownFiles(view.notes), { name: 'memory.json', text: `${JSON.stringify(json, null, 2)}\n` }], at)
}

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff
  for (const byte of bytes) {
    crc ^= byte
    for (let n = 0; n < 8; n++) crc = crc & 1 ? 0xedb88320 ^ (crc >>> 1) : crc >>> 1
  }
  return (crc ^ 0xffffffff) >>> 0
}

function zip(files: readonly { name: string; text: string }[], at: Date): Uint8Array {
  const text = new TextEncoder()
  const time = (at.getUTCHours() << 11) | (at.getUTCMinutes() << 5) | (at.getUTCSeconds() >> 1)
  const date = ((at.getUTCFullYear() - 1980) << 9) | ((at.getUTCMonth() + 1) << 5) | at.getUTCDate()
  /** Each number with its size in bytes, the low byte first. */
  const bytes = (...parts: [number, 2 | 4][]) => Uint8Array.from(parts.flatMap(([value, size]) => Array.from({ length: size }, (_, n) => (value >>> (8 * n)) & 0xff)))
  const locals: Uint8Array[] = []
  const entries: Uint8Array[] = []
  let offset = 0
  for (const file of files) {
    const [name, data] = [text.encode(file.name), text.encode(file.text)]
    // 0x0800: the names are UTF-8. Method 0: stored.
    const common: [number, 2 | 4][] = [[20, 2], [0x0800, 2], [0, 2], [time, 2], [date, 2], [crc32(data), 4], [data.length, 4], [data.length, 4], [name.length, 2], [0, 2]]
    const local = bytes([0x04034b50, 4], ...common)
    entries.push(bytes([0x02014b50, 4], [20, 2], ...common, [0, 2], [0, 2], [0, 2], [0, 4], [offset, 4]), name)
    locals.push(local, name, data)
    offset += local.length + name.length + data.length
  }
  const size = entries.reduce((sum, one) => sum + one.length, 0)
  return joined([...locals, ...entries, bytes([0x06054b50, 4], [0, 4], [files.length, 2], [files.length, 2], [size, 4], [offset, 4], [0, 2])])
}
function joined(parts: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, one) => sum + one.length, 0))
  let at = 0
  for (const part of parts) {
    out.set(part, at)
    at += part.length
  }
  return out
}

const NOT_AN_EXPORT = 'That is not a Nexus memory export. Choose the nexus-memory.zip that Export saved.'

/** `memory.json` in a ZIP. Only one that is stored is read. */
function jsonIn(bytes: Uint8Array): Uint8Array {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const wrong = () => new Error(NOT_AN_EXPORT)
  try {
    let end = bytes.length - 22
    while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--
    if (end < 0) throw wrong()
    let at = view.getUint32(end + 16, true)
    for (let left = view.getUint16(end + 10, true); left > 0; left--) {
      if (view.getUint32(at, true) !== 0x02014b50) throw wrong()
      const [name, extra, comment] = [28, 30, 32].map((field) => view.getUint16(at + field, true)) as [number, number, number]
      if (/(^|\/)memory\.json$/.test(new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + name)))) {
        if (view.getUint16(at + 10, true) !== 0) throw new Error('That ZIP was compressed again. Unzip it and choose its memory.json.')
        const local = view.getUint32(at + 42, true)
        const from = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true)
        return bytes.subarray(from, from + view.getUint32(at + 20, true))
      }
      at += 46 + name + extra + comment
    }
  } catch (error) {
    throw error instanceof RangeError ? wrong() : error
  }
  throw wrong()
}

const LARGEST = 2 * 1024 * 1024
/** A file the person picked: a Nexus export, or text with one fact on each line. */
export function readMemoryFile(bytes: Uint8Array): { notes: Note[] } | { text: string } {
  if (bytes.length > LARGEST) throw new Error('That file is too large to be a memory file.')
  const zipped = bytes[0] === 0x50 && bytes[1] === 0x4b
  let text: string
  try {
    text = new TextDecoder('utf-8', { fatal: true }).decode(zipped ? jsonIn(bytes) : bytes)
  } catch (error) {
    if (zipped) throw error
    throw new Error('That file is not text. Choose a Markdown or text file.', { cause: error })
  }
  if (!zipped && !text.trimStart().startsWith('{')) return { text }
  try {
    return { notes: memoryOf(JSON.parse(text)).notes }
  } catch (error) {
    throw new Error(NOT_AN_EXPORT, { cause: error })
  }
}
