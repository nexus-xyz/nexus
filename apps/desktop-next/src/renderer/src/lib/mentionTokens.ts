// What a message names: other sessions, files and folders, in the forms that the composer writes and the agents read.
// A session is `[title](session:<id>)`, a file `@path` or `@"path with spaces"`, a folder `@dir/`. The workbench reads
// the same session links and gives the agent their context.

export type MentionToken =
  | { kind: 'text'; text: string }
  | { kind: 'session'; text: string; id: string; title: string }
  | { kind: 'file'; text: string; path: string }
  | { kind: 'folder'; text: string; path: string }

export type Mention = Exclude<MentionToken, { kind: 'text' }>

/** The longest title a session link carries. */
const TITLE_MOST = 60

/** A title that fits between the brackets of a link: no brackets, parentheses or backslashes, one line, at most 60 characters. */
export function linkTitle(title: string): string {
  const clean = title.replace(/[[\]()\\]/g, ' ').replace(/\s+/g, ' ').trim()
  if (!clean) return 'session'
  const letters = [...clean]
  return letters.length > TITLE_MOST ? `${letters.slice(0, TITLE_MOST - 1).join('').trimEnd()}…` : clean
}

/** What the text of a message holds for a session: its link. */
export const sessionMention = (id: string, title: string) => `[${linkTitle(title)}](session:${id})`

/** The agents read a path with spaces only between quotes. */
export const pathMention = (path: string) => (/\s/.test(path) ? `@"${path}"` : `@${path}`)

// A session link; a quoted path; a bare path. A bare path ends in a letter, a digit, `_` or `/`, so that a full stop or a
// comma after it stays text. "@" counts only at the start of a word, so an address such as ana@acme.com is no mention.
const TOKEN = /\[([^[\]\n]*)\]\(session:([^\s()]+)\)|(?<=^|[\s(])@(?:"([^"\n]+)"|([\p{L}\p{N}_./+-]*[\p{L}\p{N}_/]))/gu
const CODE = /`[^`\n]+`/g

/** A path names a file when it has an ending (`.ts`), a folder when it ends in `/`. A person or a package has neither. */
function pathToken(text: string, raw: string): Mention | undefined {
  const path = raw.replace(/^(?:\.\/)+/, '')
  if (!path || path.includes('//')) return
  if (path.endsWith('/')) return path.length > 1 ? { kind: 'folder', text, path } : undefined
  if (/[^/]\.\w+$/.test(path)) return { kind: 'file', text, path }
}

function tokensOf(text: string, out: MentionToken[]) {
  let last = 0
  for (const match of text.matchAll(TOKEN)) {
    const [whole, title, id, quoted, bare] = match
    const found: Mention | undefined = id !== undefined ? { kind: 'session', text: whole, id, title: title!.trim() || 'session' } : pathToken(whole, quoted ?? bare!)
    if (!found) continue
    if (match.index > last) out.push({ kind: 'text', text: text.slice(last, match.index) })
    out.push(found)
    last = match.index + whole.length
  }
  if (last < text.length) out.push({ kind: 'text', text: text.slice(last) })
}

/** The message in pieces: its words, and each session, file and folder that it names. `code` between ticks names nothing.
 *  The pieces' texts, joined, are the message again. */
export function mentionTokens(text: string): MentionToken[] {
  const out: MentionToken[] = []
  let last = 0
  for (const code of text.matchAll(CODE)) {
    tokensOf(text.slice(last, code.index), out)
    out.push({ kind: 'text', text: code[0] })
    last = code.index + code[0].length
  }
  tokensOf(text.slice(last), out)
  // Neighbouring words are one piece.
  return out.reduce<MentionToken[]>((all, one) => {
    const before = all.at(-1)
    if (before?.kind === 'text' && one.kind === 'text') all[all.length - 1] = { kind: 'text', text: before.text + one.text }
    else all.push(one)
    return all
  }, [])
}

/** The last part of a path: `login.ts` of `src/auth/login.ts`, `auth/` of `src/auth/`. */
export function baseName(path: string): string {
  const folder = path.endsWith('/')
  const parts = path.replace(/\/+$/, '').split('/')
  return `${parts.at(-1) || path}${folder ? '/' : ''}`
}
