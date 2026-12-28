import { showHidden } from './links'
import { WRITE_TOOL } from './nexus-agent/words'

// What a waiting request says in a notification, and whether it may be allowed from there
// (crates/nexus-desktop-core/src/notify_text.rs and notify_buttons.rs).

/** The most of a command or an address that a notification shows. */
const ASK_CHARS = 120

export interface Asked {
  kind: 'approval' | 'question' | 'plan'
  body: string
  /** The body shows the whole command or address, so "Allow once" is safe to offer. */
  allow: boolean
}

/** What may come beside a command or an address without a word in the notification. Anything else is read in the app. */
const QUIET: Record<string, readonly string[]> = { Bash: ['command', 'description', 'timeout'], WebFetch: ['url'] }

const text = (input: Record<string, unknown>, key: string) => (typeof input[key] === 'string' ? (input[key] as string) : '')
const cut = (words: string, most = ASK_CHARS) => {
  // Written out first: a space would take the place of some.
  const chars = [...showHidden(words).replace(/\s+/g, ' ').trim()]
  return chars.length > most ? `${chars.slice(0, most - 1).join('').trimEnd()}…` : chars.join('')
}
/** The end of a path says which file it is. */
const cutPath = (path: string) => ([...path].length > ASK_CHARS ? `…${[...path].slice(1 - ASK_CHARS).join('')}` : path)

export function asked(tool: string, input: Record<string, unknown>, description?: string): Asked {
  if (tool === 'AskUserQuestion') {
    const questions = Array.isArray(input.questions) ? (input.questions as { question?: unknown }[]) : []
    const first = cut(typeof questions[0]?.question === 'string' ? questions[0].question : '')
    return { kind: 'question', allow: false, body: !first ? 'Has a question for you' : questions.length > 1 ? `Asks: ${first} (and ${questions.length - 1} more)` : `Asks: ${first}` }
  }
  // Its own card says all of it, so nothing is allowed from here.
  if (tool === WRITE_TOOL) return { kind: 'approval', allow: false, body: `Needs your approval: ${cut(text(input, 'summary')) || 'open it to see the request'}` }
  // Only what it is called. It is typed in the app and nowhere else.
  if (tool === 'request_secret') return { kind: 'approval', allow: false, body: cut(text(input, 'name')) ? `Asks for a secret: ${cut(text(input, 'name'))}` : 'Asks for a secret' }
  if (tool === 'ExitPlanMode') return { kind: 'plan', allow: false, body: 'Has a plan for you to approve' }
  const command = tool === 'Bash' ? text(input, 'command') : ''
  const url = tool === 'WebFetch' ? text(input, 'url') : ''
  const path = text(input, 'file_path') || text(input, 'notebook_path') || text(input, 'path')
  const mcp = /^mcp__(.+?)__(.+)$/.exec(tool)
  const body = command
    ? `Wants to run: ${cut(command)}`
    : url
      ? `Wants to fetch: ${cut(url)}`
      : tool === 'Write' && path
        ? `Wants to write: ${cutPath(path)}`
        : ['Edit', 'MultiEdit', 'NotebookEdit'].includes(tool) && path
          ? `Wants to edit: ${cutPath(path)}`
          : mcp
            ? `Wants to use ${mcp[2]} (${mcp[1]})`
            : description && cut(description)
              ? `Needs your approval: ${cut(description)}`
              : tool.trim()
                ? `Needs your approval for ${tool}`
                : 'Needs your approval'
  const said = command || url
  const whole = said.trim()
  // Exactly what is shown, and nothing beside it: `dangerouslyDisableSandbox` or a folder makes it another request.
  const same = !!whole && cut(whole) === whole && showHidden(said) === said
  return { kind: 'approval', body: showHidden(body), allow: same && Object.keys(input).every((key) => QUIET[tool]?.includes(key)) }
}

/** The most of a sub-agent's name that a notification shows. */
const NAME_CHARS = 60

/** What each approval among a session's events asks for. One from a sub-agent says which, by the name its call gave it. */
export function asksIn(events: readonly unknown[]): Map<string, Asked> {
  const names = new Map<string, string>()
  const found = new Map<string, Asked>()
  for (const event of events as Record<string, unknown>[]) {
    const { kind, requestId, tool, input, description, parent } = event
    const given = (input ?? {}) as Record<string, unknown>
    if (kind === 'tool' && (event.name === 'Agent' || event.name === 'Task') && typeof event.id === 'string') {
      const said = cut(text(given, 'description'), NAME_CHARS)
      if (said) names.set(event.id, said)
    } else if (kind === 'task' && event.status === 'running' && typeof event.taskId === 'string') {
      const said = names.get(String(event.toolUseId)) ?? cut(text(event, 'description'), NAME_CHARS)
      if (said) names.set(event.taskId, said)
    } else if (kind === 'approval' && typeof requestId === 'string' && typeof tool === 'string') {
      const what = asked(tool, given, typeof description === 'string' ? description : undefined)
      const who = typeof parent === 'string' ? names.get(parent) : undefined
      found.set(requestId, who ? { ...what, body: `The sub-agent “${who}” ${what.body.charAt(0).toLowerCase()}${what.body.slice(1)}` } : what)
    }
  }
  return found
}
