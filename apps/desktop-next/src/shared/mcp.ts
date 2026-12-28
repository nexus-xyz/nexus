import type { McpServerInput } from './nexus-kit/protocol/types'

/** A server's name as Nexus keeps one: letters, digits, `-` and `_`. Empty when nothing of it is left. */
export const serverName = (raw: string) => raw.trim().replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^-+/, '').slice(0, 64).replace(/-+$/, '')

export const NAMED = /token|key|secret|passw|pwd|auth|credential|cookie|session/i
const SHAPES = /^(sk-|gh[pousr]_|github_pat_|xox[a-z]-|glpat-|akia|eyj)/i
const UUID = /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i
/** Long, and mixed as no name of a package or a folder is. */
const random = (text: string) =>
  text.length >= 32 && /\d/.test(text) && ((/[a-z]/.test(text) && /[A-Z]/.test(text)) || text.split(/[-_]/).some((run) => run.length >= 20 && /\d/.test(run) && /[a-z]/i.test(run)))
/** A reference such as `${TOKEN}` holds no value. */
export const refers = (text: string) => /^(bearer\s+)?\$(\w+|\{\w+\})$/i.test(text.trim())

/** Whether a text holds something that looks like a key or a password. */
export function holdsKey(text: string): boolean {
  if (/:\/\/[^/\s]*@/.test(text)) return true
  const named = /^-*([\w.-]+)(?:\s*=|:\s)\s*(\S.*)$/.exec(text)
  if (named && !text.includes('://') && NAMED.test(named[1]!) && !refers(named[2]!)) return true
  if (/\bbearer\s+[^\s$]|:\s*basic\s+[^\s$]/i.test(text)) return true
  return text.split(/[\s/:?&=,;"'@]+/).some((part) => SHAPES.test(part) || UUID.test(part) || random(part))
}

/** A folder of this computer, which names the person and is on no other computer. */
const LOCAL = /(^|[=:,\s])(~|\/(home|users|root|tmp|mnt|media|volumes|private|var|opt)\b|[a-z]:[\\/]|\\\\)/i
const reachable = (url: URL) => url.hostname.includes('.') && !/^[\d.]+$/.test(url.hostname) && !/\.(local|localhost|internal|lan|home|test)$/i.test(url.hostname)

/**
 * A server as others would get it in a published setup, or why it stays out. Only its name, its command or address and
 * the names of its values. What is in doubt stays out: a published key is out for good.
 */
export function shareable({ name: own, runs, secrets = [] }: McpServerInput): { server: McpServerInput } | { why: string } {
  const name = own.toLowerCase()
  const names = secrets.map((one) => one.name)
  if (!/^[a-z0-9_-]{1,64}$/.test(name)) return { why: "its name can't be published" }
  if (!names.every((one) => (runs.kind === 'url' ? /^[\w-]{1,64}$/ : /^[A-Z0-9_]{1,64}$/).test(one)) || names.length > 32) return { why: "the name of one of its values can't be published" }
  if (names.some(holdsKey)) return { why: 'something in it looks like a key' }
  if (runs.kind === 'url') {
    if (!runs.url.startsWith('https://') || !URL.canParse(runs.url)) return { why: 'only an https address can be published' }
    const url = new URL(runs.url)
    if (holdsKey(runs.url) || url.hash || [...url.searchParams].some(([one, value]) => (NAMED.test(one) && !refers(value)) || holdsKey(value))) return { why: 'its address looks like it holds a key' }
    if (!reachable(url)) return { why: 'only you can reach its address' }
  } else {
    const line = [runs.command, ...(runs.args ?? [])]
    if (line.some((one, at) => holdsKey(one) || (/^-/.test(line[at - 1] ?? '') && !line[at - 1]!.includes('=') && !/^-/.test(one) && NAMED.test(line[at - 1]!) && !refers(one)))) return { why: 'its command looks like it holds a key' }
    if (line.some((one) => LOCAL.test(one))) return { why: 'its command uses a folder of this computer' }
    if (line.length > 33 || line.some((one) => /\p{Cc}/u.test(one))) return { why: "its command can't be published" }
  }
  return { server: { name, runs, secrets: names.map((one) => ({ name: one })) } }
}
