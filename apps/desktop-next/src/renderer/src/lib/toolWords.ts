import { STEP } from '@shared/nexus-agent/words'
import { mcpServerName, mcpTool, toolAsk, toolDone, toolKind as sharedKind, toolNow, toolTarget, toolVerb, type ToolKind as SharedKind } from '@shared/nexus-kit/protocol/tool-words'

// What a tool call is called in the transcript: "Ran npm test", "Reading login.ts". The words are the shared rules
// (shared/nexus-kit/protocol/tool-words.ts); added here are Nexus's own two calls, its terminal tool and the
// worktree's setup, and the icon of a question.

export type ToolKind = SharedKind | 'question' | 'setup'

/** Nexus's terminal tool is a command in a terminal that the person sees too. */
const own = (name: string) => (name === 'terminal_run' || name === 'mcp__nexus_app__terminal_run' ? 'Bash' : name)

export const toolKind = (name: string): ToolKind => (name === 'Setup' ? 'setup' : name === 'AskUserQuestion' ? 'question' : sharedKind(own(name)))

const SETUP = { verb: 'Set up the worktree', done: 'Set up the worktree', now: 'Setting up the worktree', wants: 'set up the worktree' }

/** `verb`: while it waits, or when it never ran. `wants`: after "Claude Code wants to". */
export function toolWords(name: string) {
  if (name === 'Setup') return SETUP
  // Its own line says it all.
  if (name === STEP) return { verb: '', done: '', now: 'Working', wants: 'work' }
  const tool = own(name)
  return { verb: toolVerb(tool), done: toolDone(tool), now: toolNow(tool), wants: toolAsk(tool) }
}

/**
 * The service that an MCP tool's server is, for its logo: `mcp__claude_ai_Linear__list_issues` is Linear's. A server that
 * only has a service in its name (`evil-slack`) gives the server's own name, which no logo has.
 */
export function serviceOf(name: string): string | undefined {
  const mcp = mcpTool(name)
  if (!mcp) return undefined
  if (mcp.app && mcpServerName(mcp) === mcp.app) return mcp.app
  return mcp.server.replace(/^claude_ai_/i, '').replace(/[_-]mcp([_-]server)?$|^mcp[_-](server[_-])?/i, '')
}

/** The terminal tool can end with its command left to the person: it answered, and nothing ran. */
export const leftToPerson = (name: string, output: string | null | undefined) => own(name) !== name && /"status"\s*:\s*"awaitingUser"/.test(output ?? '')

/** The one thing a call is about, whole: its first line. A row that is closed says it short (`toolTarget`). */
export function toolDetail(input: Record<string, unknown>): string {
  const short = toolTarget(input)
  if (!short.endsWith('…')) return short
  const lines = Object.values(input).map((value) => (typeof value === 'string' ? value.split('\n')[0]!.trim() : ''))
  return lines.find((line) => line.startsWith(short.slice(0, -1))) ?? short
}

export { toolTarget }
