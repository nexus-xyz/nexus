// Pure text helpers. No React, no window, no clock of their own.

/** "now", "5m", "3h", "2d", "4w". */
export function age(at: number, now: number): string {
  const minutes = Math.floor((now - at) / 60_000)
  if (minutes < 1) return 'now'
  if (minutes < 60) return `${minutes}m`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours}h`
  const days = Math.floor(hours / 24)
  return days < 7 ? `${days}d` : `${Math.floor(days / 7)}w`
}

/** "14 s", "2 min 5 s", "2 h 24 min", "3 d 4 h": the two units that count. */
export function duration(ms: number): string {
  const seconds = Math.max(1, Math.round(ms / 1000))
  if (seconds < 60) return `${seconds} s`
  const two = (count: number, per: number, unit: string, small: string) => `${Math.floor(count / per)} ${unit}${count % per ? ` ${count % per} ${small}` : ''}`
  if (seconds < 3600) return two(seconds, 60, 'min', 's')
  const minutes = Math.floor(seconds / 60)
  return minutes < 24 * 60 ? two(minutes, 60, 'h', 'min') : two(Math.floor(minutes / 60), 24, 'd', 'h')
}

/** "850", "1.2k", "41k", "1.5M". */
export function compact(count: number): string {
  if (count < 1000) return String(count)
  const short = (value: number, digits: number, unit: string) => `${value.toFixed(digits).replace(/\.0$/, '')}${unit}`
  return count < 1_000_000 ? short(count / 1000, count < 10_000 ? 1 : 0, 'k') : short(count / 1_000_000, 1, 'M')
}

/** Spend below a cent keeps the precision of the calls that make it up. */
// As the website says it: in en-US, and to the nearest cent with a half going up, also when a float holds a hair less.
const dollars = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' })
// Six places for microdollars, eight for the finest spend the API reports: enough to keep a cent's fractions exact,
// and short enough that the noise of a float calculation (0.002813999999999983) rounds back to 0.002814.
const small = new Intl.NumberFormat('en-US', { minimumFractionDigits: 6, maximumFractionDigits: 8 })
const cents = (n: number) => {
  const rounded = Math.round(Math.round(Math.abs(n) * 1_000_000) / 10_000) / 100
  return n < 0 && rounded !== 0 ? -rounded : rounded
}
const finite = (n: number | null | undefined) => (typeof n === 'number' && Number.isFinite(n) ? n : 0)
/** Real spend: "$0.18", "$50.00", and "$0.002814" below a cent. */
export const dollarsOf = (usd: number | null | undefined): string => {
  const n = finite(usd)
  const abs = Math.abs(n)
  // Round at the eighth place before choosing the branch: 0.009999999 is a cent, not $0.010000.
  const fine = Math.round(abs * 1e8) / 1e8
  if (fine >= 1e-8 && fine < 0.01) return `${n < 0 ? '-' : ''}$${small.format(fine)}`
  return dollars.format(cents(n))
}

/** An estimate at API prices: "$0.18". Less than a cent is said as such. */
export const estimateOf = (usd: number | null | undefined): string => {
  const n = finite(usd)
  return n > 0 && n < 0.005 ? '<$0.01' : dollars.format(cents(n))
}

/**
 * `Intl` formats, made once: `toLocaleString` makes a new one for each call, and each row of a transcript has a time.
 * They start over when the computer's time zone changes.
 */
const formats = new Map<string, Intl.DateTimeFormat>()
let zone: number | undefined
function format(at: string, name: string, options: Intl.DateTimeFormatOptions): string {
  const time = new Date(at)
  if (Number.isNaN(time.getTime())) return 'Invalid Date'
  const here = new Date().getTimezoneOffset()
  if (here !== zone) formats.clear()
  zone = here
  let made = formats.get(name)
  if (!made) formats.set(name, (made = new Intl.DateTimeFormat('en-US', options)))
  return made.format(time)
}

/** "Nov 6, 2026, 3:42 PM GMT-3". */
export const exactTime = (at: string): string => format(at, 'exact', { month: 'short', day: 'numeric', year: 'numeric', hour: 'numeric', minute: '2-digit', timeZoneName: 'short' })

/** "Nov 6, 2026". */
export const dayOf = (at: string): string => format(at, 'day', { month: 'short', day: 'numeric', year: 'numeric' })

/** "3:40 PM", for the time beside a message. */
export const timeOfDay = (at: string): string => format(at, 'time', { hour: 'numeric', minute: '2-digit' })

/** "3:40:12 PM", for the steps of a run. */
export const timeWithSeconds = (at: string): string => format(at, 'seconds', { hour: 'numeric', minute: '2-digit', second: '2-digit' })

/** "0:12". */
export function clock(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}

export function initials(name: string | null | undefined): string {
  const [first = '', second = ''] = (name ?? '').trim().split(/\s+/)
  return ((first[0] ?? '') + (second[0] ?? '')).toUpperCase() || '·'
}

/** An agent's name for people. */
export const agentName = (agent: string | null | undefined): string => AGENTS[agent ?? ''] ?? 'The agent'
/** The agent of a session: one of the person's own by the name it has. */
export const agentOf = ({ agent, customAgent }: { agent?: string | null; customAgent?: { name?: string | null } | null }): string => customAgent?.name ?? agentName(agent)
/** A model as people call it: "Opus 5.6" for `claude-opus-5-6`. One whose name says nothing more stays as it is. */
export function modelName(id: string): string {
  const bare = id.split('/').at(-1)!
  const claude = /^claude-([a-z]+)-(\d+)(?:[-.](\d{1,2}))?(?:-\d{8})?$/.exec(bare)
  if (claude) return `${capital(claude[1]!)} ${claude[2]}${claude[3] ? `.${claude[3]}` : ''}`
  const gpt = /^gpt-([\d.]+)((?:-[a-z]+)*)$/.exec(bare)
  return gpt ? `GPT-${gpt[1]}${gpt[2]!.replace(/-([a-z]+)/g, (_, word: string) => ` ${capital(word)}`)}` : bare
}
const capital = (word: string) => word[0]!.toUpperCase() + word.slice(1)
const AGENTS: Record<string, string> = { claude: 'Claude Code', codex: 'Codex', nexus: 'Nexus', grok: 'Grok', opencode: 'OpenCode', antigravity: 'Antigravity', copilot: 'GitHub Copilot', muse: 'Muse Code', vibe: 'Mistral Vibe', acp: 'Your agent' }

/** "Claude" of Claude Code: the plan's name. */
export const planOf = (agent: string | null | undefined) => (agent === 'claude' ? 'Claude' : agent === 'codex' ? 'ChatGPT' : agentName(agent))
