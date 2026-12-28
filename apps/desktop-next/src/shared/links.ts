// `nexus://` links. A link comes from any page or app, so it only fills in a draft or
// opens a view: it never sends, installs or changes anything. A port of crates/nexus-desktop-core/src/prompt_link.rs
// and install_link.rs.

export interface PromptLink {
  kind: 'new'
  prompt: string
  /** `github.com/acme/app` */
  repo: string | null
  agent: string | null
  model: string | null
  /** What the link asked for that could not be used, for the person. */
  notes: string[]
}
export interface InstallLink {
  kind: 'install'
  handle: string
  item: string
  /** The handle of the person who shared it. */
  referrer: string | null
}
export type NexusLink = PromptLink | InstallLink | { kind: 'agents' } | { kind: 'open' } | { kind: 'refused'; reason: string }

export const MAX_LINK = 100_000
export const MAX_PROMPT = 8_000
/** The most links that wait for a window: a page that opens links in a loop cannot fill the memory. */
export const MAX_WAITING = 8

/** A `nexus:` link of a reasonable size. Anything else is dropped without a word. */
export const isNexusLink = (text: string) => text.length <= MAX_LINK && /^nexus:/i.test(text)

/** Characters that show nothing and can hide instructions from the person who reads the prompt. */
const INVISIBLE =
  // eslint-disable-next-line no-control-regex, no-misleading-character-class
  /[\u0000-\u0008\u000B-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B-\u200F\u2028-\u202E\u2060-\u206F\u3164\uFE00-\uFE0F\uFEFF\uFFA0\uFFF0-\uFFFB\uE000-\uF8FF\u{1D173}-\u{1D17A}\u{E0000}-\u{E0FFF}\u{F0000}-\u{10FFFF}]/u
const PICTURE = /[\p{Extended_Pictographic}\u{1F3FB}-\u{1F3FF}]/u

/** Whether the character at `at` shows nothing. The joints of an emoji do not count: they show in it. */
function isHidden(chars: readonly string[], at: number): boolean {
  const char = chars[at]!
  if (!INVISIBLE.test(char)) return false
  const before = chars[at - 1] ?? ''
  return !(char === '\uFE0F' ? PICTURE.test(before) : char === '\u200D' && (PICTURE.test(before) || before === '\uFE0F') && PICTURE.test(chars[at + 1] ?? ''))
}

/** The same text with each hidden character written out, as in `⟨U+202E⟩`: for what a person allows. */
export function showHidden(text: string): string {
  const chars = [...text.replace(/\r\n/g, '\n')]
  return chars.map((char, at) => (isHidden(chars, at) ? `⟨U+${char.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}⟩` : char)).join('')
}

/** Line breaks made one kind, hidden characters out, at most `MAX_PROMPT` characters. Joined emoji stay whole. */
export function cleanPrompt(raw: string): { text: string; hidden: boolean; cut: boolean } {
  const chars = [...raw.replace(/\r\n?|[\u2028\u2029]/g, '\n')]
  let hidden = false
  const kept = chars.filter((_, at) => {
    if (!isHidden(chars, at)) return true
    hidden = true
    return false
  })
  const text = [...kept.join('').trim()]
  const cut = text.length > MAX_PROMPT
  return { text: cut ? text.slice(0, MAX_PROMPT).join('').trimEnd() : text.join(''), hidden, cut }
}

/** `owner/name`, a URL or `git@host:owner/name.git`, as `host/owner/name` in lower case. Null: none can be read. */
export function repoOf(text: string): string | null {
  const value = text.trim()
  if (!value || value.length > 300 || /^[/.~\\]/.test(value)) return null
  let host: string
  let path: string
  const ssh = /^[^/:]*@([^/:]+):(?!\/)(.+)$/.exec(value)
  if (ssh) [, host, path] = ssh as unknown as [string, string, string]
  else if (value.includes('://')) {
    if (!URL.canParse(value)) return null
    const url = new URL(value)
    if (!/^(https?|ssh|git|git\+ssh|ssh\+git):$/.test(url.protocol)) return null
    host = url.hostname
    path = url.pathname
  } else {
    const parts = value.split('/')
    host = parts[0]!.includes('.') ? parts.shift()! : 'github.com'
    path = parts.join('/')
  }
  host = host.toLowerCase().replace(/^www\.github\.com$/, 'github.com')
  let segments = path.replace(/^\/+|\/+$/g, '').replace(/\.git$/i, '').split('/')
  if (host === 'github.com') segments = segments.slice(0, 2)
  const fits = /^[a-z0-9.-]+$/.test(host) && segments.length >= 2 && segments.every((one) => /^[\w.-]+$/.test(one) && one !== '.' && one !== '..')
  return fits ? `${host}/${segments.join('/').toLowerCase()}` : null
}

const ident = (text: string) => {
  const name = text.trim().toLowerCase()
  return /^[a-z0-9_.-]{1,64}$/.test(name) && name !== '.' && name !== '..' ? name : null
}
const short = (text: string) => {
  const words = [...cleanPrompt(text).text.split(/\s+/).join(' ')]
  return words.length > 60 ? `${words.slice(0, 60).join('')}…` : words.join('')
}
const refused = (reason: string): NexusLink => ({ kind: 'refused', reason })

/** Reads a link. One that Nexus does not open comes back with a sentence for the person. */
export function readLink(text: string): NexusLink {
  const raw = text.trim()
  if (!isNexusLink(raw) || !URL.canParse(raw)) return refused("This link couldn't be read.")
  const url = new URL(raw)
  // Only the exact address: no query, account or spelling of it.
  if (/^nexus:\/\/settings\/agents$/i.test(raw)) return { kind: 'agents' }
  // The end of a trip through the browser, such as GitHub's: Nexus comes forward and nothing else.
  if (/^nexus:\/\/open\/?$/i.test(raw)) return { kind: 'open' }
  if (url.username || url.password || url.port) return refused("This link couldn't be read.")
  const parts = `${url.hostname}${url.pathname}`.split('/').filter(Boolean)
  if (parts[0]?.toLowerCase() === 'install') {
    if (parts.length !== 3) return refused('An install link names one item: nexus://install/<handle>/<item>.')
    const [handle, item] = [ident(parts[1]!), ident(parts[2]!)]
    if (!handle || !item) return refused('This install link names no item that Nexus can look up.')
    // A bad `ref` still opens the item.
    return { kind: 'install', handle, item, referrer: ident(url.searchParams.get('ref') ?? '') }
  }
  if (parts.length !== 1 || parts[0]!.toLowerCase() !== 'new') return refused("Nexus doesn't open this kind of link. It opens nexus://new?prompt=… and nexus://install/…")

  const get = (name: string) => url.searchParams.get(name)?.trim() || null
  const notes: string[] = []
  const { text: prompt, hidden, cut } = cleanPrompt(get('prompt') ?? '')
  if (hidden) notes.push('Hidden characters were removed from the prompt.')
  if (cut) notes.push(`The prompt was longer than ${MAX_PROMPT} characters, and was cut.`)
  const askedRepo = get('repo')
  const repo = askedRepo && repoOf(askedRepo)
  if (askedRepo && !repo) notes.push(`The repository in the link, “${short(askedRepo)}”, couldn't be read.`)
  const askedAgent = get('agent') ?? get('provider')
  const agent = askedAgent && ['claude', 'codex'].includes(askedAgent.toLowerCase()) ? askedAgent.toLowerCase() : null
  if (askedAgent && !agent) notes.push(`Nexus doesn't run the agent of the link, “${short(askedAgent)}”. Your usual one is used.`)
  const askedModel = get('model')
  const model = askedModel && /^[a-z0-9][\w.:/@[\]-]{0,127}$/i.test(askedModel) ? askedModel : null
  if (askedModel && !model) notes.push("Couldn't read the model in the link, so your usual model is used.")
  return { kind: 'new', prompt, repo, agent, model, notes }
}
