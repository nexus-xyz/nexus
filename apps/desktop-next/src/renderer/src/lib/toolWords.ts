import { STEP } from '@shared/nexus-agent/words'
import { mcpServerName, mcpTool, toolAsk, toolDone, toolKind as sharedKind, toolNow, toolTarget, toolVerb, type ToolKind as SharedKind } from '@shared/nexus-kit/protocol/tool-words'
import { connectorName } from './names'

// What a tool call is called in the transcript: "Ran npm test", "Reading login.ts". The words are the shared rules
// (shared/nexus-kit/protocol/tool-words.ts); added here are Nexus's own two calls, its terminal tool and the
// worktree's setup, and the icon of a question.

export type ToolKind = SharedKind | 'question' | 'setup'

/** Nexus's terminal tool is a command in a terminal that the person sees too. */
const own = (name: string) => (name === 'terminal_run' || name === 'mcp__nexus_app__terminal_run' ? 'Bash' : name)

export const toolKind = (name: string): ToolKind => (name === 'Setup' ? 'setup' : name === 'AskUserQuestion' ? 'question' : sharedKind(own(name)))

const SETUP = { verb: 'Set up the worktree', done: 'Set up the worktree', now: 'Setting up the worktree', wants: 'set up the worktree' }

/** `verb`: while it waits, or when it never ran. `wants`: after "Claude Code wants to". `input`: names the service of a call that goes through Nexus. */
export function toolWords(name: string, input?: Record<string, unknown>) {
  if (name === 'Setup') return SETUP
  // Its own line says it all.
  if (name === STEP) return { verb: '', done: '', now: 'Working', wants: 'work' }
  const tool = own(name)
  const service = tool === 'Bash' ? undefined : serviceCall(name, input)
  if (service) {
    const words = `${service.name} · ${service.act}`
    return { verb: words, done: words, now: words, wants: toolAsk(tool) }
  }
  return { verb: toolVerb(tool), done: toolDone(tool), now: toolNow(tool), wants: toolAsk(tool) }
}

/** Nexus's own names for the server of its tools. */
const NEXUS = /^nexus(_app|_browser)?$/
const sentence = (words: string) => words.slice(0, 1).toUpperCase() + words.slice(1)
/** `list_issues` and `listIssues` in words. */
const inWords = (slug: string) => slug.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/[_-]+/g, ' ').trim().toLowerCase()

interface ServiceCall {
  /** For its logo: `google_calendar`. */
  service: string
  /** "Google Calendar" */
  name: string
  /** "List events" */
  act: string
}

/**
 * The service that a call goes to: `mcp__claude_ai_Linear__list_issues` is Linear's "List issues", and Nexus's own
 * `read_connector` says the service in its input. A server that only has a service in its name (`evil-slack`) keeps its
 * raw name, which no logo has.
 */
export function serviceCall(name: string, input?: Record<string, unknown>): ServiceCall | undefined {
  if (!/^mcp__|connector$/i.test(name)) return undefined
  const mcp = mcpTool(name)
  const ours = !mcp || NEXUS.test(mcp.server)
  if (ours && /(read|write)_?connector$/i.test(name) && typeof input?.connector === 'string' && input.connector)
    return { service: input.connector, name: connectorName(input.connector), act: typeof input.operation === 'string' && input.operation ? sentence(inWords(input.operation)) : 'Read' }
  if (!mcp) return undefined
  const act = sentence(mcp.tool)
  if (ours) return { service: 'nexus', name: 'Nexus', act }
  if (mcp.app && mcpServerName(mcp) === mcp.app) return { service: mcp.app, name: mcp.app, act }
  // Claude puts this before the names of an account's connectors.
  const server = mcp.server.replace(/^claude_ai_/, '')
  return { service: server.replace(/[_-]mcp([_-]server)?$|^mcp[_-](server[_-])?/i, ''), name: server === mcp.server ? server : server.replaceAll('_', ' '), act }
}
export const serviceOf = (name: string, input?: Record<string, unknown>) => serviceCall(name, input)?.service

/** What a call is about is in `input.input` when it goes through Nexus's own connector tools. */
export const askedOf = (name: string, input: Record<string, unknown>) => (/connector$/i.test(name) && input.input && typeof input.input === 'object' ? (input.input as Record<string, unknown>) : input)

const NAMED = /\b(Slack|Linear|GitHub|GitLab|Notion|Gmail|Google (?:Calendar|Drive|Sheets|Contacts|Tasks)|Figma|Sentry|Stripe|Jira|Asana|HubSpot|Salesforce|Vercel|Zoom|Dropbox|Airtable|Outlook|OneDrive|Datadog|PagerDuty|PostHog)\b/
/** The service that a line of Nexus names: "Searching Slack". */
export const serviceNamed = (line: string) => NAMED.exec(line)?.[1]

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
