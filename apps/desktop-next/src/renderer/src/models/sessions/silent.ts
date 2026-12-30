// A watched command that printed nothing for a while, as its notice says it. The engine names it in the notice's kind
// (`NoticeKind::Silent` in nexus-session-types). A row logged before that kind has only its words, read here as they were.

/** A watched command that printed nothing for `minutes`, so its agent was told it may be hung. */
export interface Silent {
  /** The command's execution id: its id in the session's terminals. */
  id: string
  /** The name the agent saw. Empty when it had none. */
  name: string
  minutes: number
  /** The last line it printed, when the engine said it. */
  last?: string
  /** False when the notice did not reach the agent. */
  delivered: boolean
  /** Why it did not reach the agent. */
  why?: string
}

/** What follows the notice when the agent was not told (nexus-workbench terminal/watch_silence.rs). */
const NOT_TOLD = ' The agent was not told: '

/** The words of the notice before it had a kind. */
const OLD = /^The watched command (?:"(.*)" \((\S+)\)|(\S+)) has printed nothing for (\d+) min; it may be hung\. Check it with terminal_read, or stop it with terminal_stop\.$/s

const word = (value: unknown) => (typeof value === 'string' ? value : '')

/** The silent command a notice tells of. `kind`: the notice's `noticeKind`. Undefined for any other notice. */
export function silentOf(kind: Record<string, unknown>, text: string): Silent | undefined {
  const cut = text.indexOf(NOT_TOLD)
  const why = cut < 0 ? undefined : text.slice(cut + NOT_TOLD.length).trim() || undefined
  if (kind.type === 'silent') {
    const minutes = typeof kind.minutes === 'number' ? kind.minutes : NaN
    if (!word(kind.id) || !Number.isFinite(minutes)) return undefined
    const delivered = kind.delivered !== false
    return { id: word(kind.id), name: word(kind.name), minutes, last: word(kind.last) || undefined, delivered, why: delivered ? undefined : why }
  }
  if (kind.type !== undefined) return undefined
  const old = OLD.exec(cut < 0 ? text.trim() : text.slice(0, cut).trim())
  if (!old) return undefined
  return { id: old[2] ?? old[3]!, name: old[1] ?? '', minutes: Number(old[4]), delivered: cut < 0, why }
}
