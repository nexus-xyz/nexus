import { STEP } from '@shared/nexus-agent/words'
import { mcpServerName, mcpTool, toolAsk, toolDone, toolKind as sharedKind, toolNow, toolTarget, toolVerb, type ToolKind as SharedKind } from '@shared/nexus-kit/protocol/tool-words'
import { connectorName } from './names'

// What a tool call is called in the transcript: "Ran npm test", "Reading login.ts". The words are the shared rules
// (shared/nexus-kit/protocol/tool-words.ts); added here is what a call to a service or to one of
// Nexus's own tools does, the worktree's setup, and the icon of a question.

export type ToolKind = SharedKind | 'question' | 'setup'

/** Nexus's terminal tool is a command in a terminal that the person sees too. */
const own = (name: string) => (name === 'terminal_run' || name === 'mcp__nexus_app__terminal_run' ? 'Bash' : name)

export const toolKind = (name: string): ToolKind => (name === 'Setup' ? 'setup' : name === 'AskUserQuestion' ? 'question' : sharedKind(own(name)))

const SETUP = { verb: 'Set up the worktree', done: 'Set up the worktree', now: 'Setting up the worktree', wants: 'set up the worktree', failed: "Couldn't set up the worktree" }
const small = (words: string) => words.slice(0, 1).toLowerCase() + words.slice(1)

export interface ToolWords {
  /** While it waits, or when it never ran. */
  verb: string
  done: string
  now: string
  /** After "Claude Code wants to". */
  wants: string
  /** When it did not work: "Couldn't list issues". */
  failed: string
  /** The service it goes to, by name, where no logo says it. */
  by?: string
}

/** `input`: names the service of a call that goes through Nexus. */
export function toolWords(name: string, input?: Record<string, unknown>): ToolWords {
  if (name === 'Setup') return SETUP
  // Its own line says it all.
  if (name === STEP) return { verb: '', done: '', now: 'Working', wants: 'work', failed: '' }
  const tool = own(name)
  const wants = toolAsk(tool)
  const service = tool === 'Bash' ? undefined : serviceCall(name, input)
  if (service) {
    const { verb, done, now } = isOwn(service) ? ownWords(name, input) : actWords(service.act)
    // Its logo names a service that people know. The raw name of any other server is never left out.
    const lead = service.known ? '' : `${service.name} · `
    return { verb: lead + verb, done: lead + done, now: lead + now, wants, failed: `${lead}Couldn't ${small(verb)}`, by: isOwn(service) ? undefined : service.name }
  }
  const verb = toolVerb(tool)
  return { verb, done: toolDone(tool), now: toolNow(tool), wants, failed: `Couldn't ${small(verb)}` }
}

// ---- What a tool's own name says it does

const REGULAR = new Set('list,search,query,fetch,create,save,update,edit,delete,remove,post,add,upload,download,open,close,merge,archive,move,start,check,comment,reply,schedule,invite,assign,request,resolve,click,type,wait,mark,rename,restore,pause,resume,describe,explain,execute,export,import,share,publish,view,report,message,preview,propose,review,approve,convert,complete,generate,look,play,install,deploy,inspect,copy,change,use,load,enable,disable,call,ask,answer,link,fold,snooze'.split(','))
const IRREGULAR: Record<string, [now: string, done: string, verb?: string]> = {
  get: ['reading', 'read', 'read'], read: ['reading', 'read'], find: ['finding', 'found'], write: ['writing', 'wrote'], send: ['sending', 'sent'], set: ['setting', 'set'], run: ['running', 'ran'], stop: ['stopping', 'stopped'],
  cancel: ['cancelling', 'cancelled'], take: ['taking', 'took'], pin: ['pinning', 'pinned'], submit: ['submitting', 'submitted'], draw: ['drawing', 'drew'], keep: ['keeping', 'kept'],
}
/** `ours`: the word is a verb for sure, so the rule may say its forms. */
const formsOf = (verb: string, ours = false): [now: string, done: string, verb: string] | undefined => {
  const known = Object.hasOwn(IRREGULAR, verb) ? IRREGULAR[verb] : undefined
  if (known) return [known[0], known[1], known[2] ?? verb]
  if (!ours && !REGULAR.has(verb)) return undefined
  return [/[^e]e$/.test(verb) ? `${verb.slice(0, -1)}ing` : `${verb}ing`, verb.endsWith('e') ? `${verb}d` : /[^aeiou]y$/.test(verb) ? `${verb.slice(0, -1)}ied` : `${verb}ed`, verb]
}

/** "List issues" while, after and before it ran. Some servers put the verb last: `issue_read`. One without a verb that is known stays as it is. */
function actWords(act: string, ours = false): Pick<ToolWords, 'verb' | 'done' | 'now'> {
  const words = small(act).split(' ')
  const last = !ours && words.length > 1 && !formsOf(words[0]!) && formsOf(words.at(-1)!)
  const [verb, about] = last ? [words.at(-1)!, words.slice(0, -1)] : [words[0]!, words.slice(1)]
  const forms = formsOf(verb, ours)
  if (!forms) return { verb: act, done: act, now: act }
  const say = (form: string) => sentence([form, ...about].join(' '))
  return { now: say(forms[0]), done: say(forms[1]), verb: say(forms[2]) }
}

/** Nexus's own tools whose names do not say it to a person. */
const OWN: Record<string, string> = {
  start_session: 'Start a session',
  message_session: 'Message a session',
  wait_sessions: 'Wait for sessions',
  subscribe_session: 'Follow a session',
  stop_session: 'Stop a session',
  archive_session: 'Archive a session',
  handoff_session: 'Hand off to a new session',
  read_session_result: "Read a session's result",
  schedule_session: 'Create a schedule',
  request_schedule_enable: 'Ask to turn on a schedule',
  message_status: 'Check a message',
  report_to_parent: 'Report back',
  keep_awake: 'Keep the computer awake',
  find_app_action: 'Look up an app action',
  terminal_open: 'Open a terminal',
  terminal_read: 'Read the terminal',
  terminal_list: 'List the terminals',
  terminal_input: 'Type in the terminal',
  terminal_stop: 'Stop a command',
  terminal_interrupt: 'Stop a command',
  terminal_request_user: 'Ask you to use the terminal',
  browser_open: 'Open a page',
  browser_screenshot: 'Take a screenshot',
  remember: 'Save to memory',
  memory_save: 'Save to memory',
  bot_memory_save: 'Save to memory',
  memory_search: 'Search memory',
  memory_get: 'Read memory',
  recall: 'Search memory',
  forget: 'Remove from memory',
  'session.rename': 'Name the session',
}

/** What one of Nexus's own tools does. An app action names itself in its input: `{id: 'session.rename'}`. */
function ownWords(name: string, input?: Record<string, unknown>): Pick<ToolWords, 'verb' | 'done' | 'now'> {
  const tool = name.replace(/^mcp__nexus(_[a-z]+)?__/, '')
  const action = tool === 'do_app_action' && typeof input?.id === 'string' ? input.id : undefined
  const known = [action, tool].map((one) => (one && Object.hasOwn(OWN, one) ? OWN[one] : undefined)).find(Boolean)
  if (known) return actWords(known, true)
  if (tool === 'do_app_action') {
    const [thing, act] = (action ?? '').split('.').map(inWords)
    const verb = act?.split(' ')[0]
    if (thing && act && verb && formsOf(verb)) return actWords(`${verb} the ${thing}${act.slice(verb.length)}`)
    return { verb: 'Use the app', now: 'Using the app', done: 'Used the app' }
  }
  if (tool.startsWith('browser_')) return { verb: 'Use the browser', now: 'Using the browser', done: 'Used the browser' }
  return actWords(sentence(inWords(tool)))
}

/** Nexus's own names for the server of its tools. */
const NEXUS = /^nexus(_app|_browser|_memory)?$/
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
  /** People know it by its logo, and its server is its own. */
  known: boolean
}
const isOwn = ({ service }: ServiceCall) => service === 'nexus'
/** One of Nexus's own tools: its name is no news to the person, and what it did is. */
export const isOwnCall = (name: string, input?: Record<string, unknown>) => {
  const service = serviceCall(name, input)
  return !!service && isOwn(service)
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
    return { service: input.connector, name: connectorName(input.connector), act: typeof input.operation === 'string' && input.operation ? sentence(inWords(input.operation)) : 'Read', known: true }
  if (!mcp) return undefined
  const act = sentence(mcp.tool)
  if (ours) return { service: 'nexus', name: 'Nexus', act, known: true }
  if (mcp.app && mcpServerName(mcp) === mcp.app) return { service: mcp.app, name: mcp.app, act, known: true }
  // Claude puts this before the names of an account's connectors.
  const server = mcp.server.replace(/^claude_ai_/, '')
  return { service: server.replace(/[_-]mcp([_-]server)?$|^mcp[_-](server[_-])?/i, ''), name: server === mcp.server ? server : server.replaceAll('_', ' '), act, known: false }
}
export const serviceOf = (name: string, input?: Record<string, unknown>) => serviceCall(name, input)?.service

/** What the picture before a call shows: what kind of work it is, and for Nexus's own tools what they work on. */
export type Picture = ToolKind | 'sessions' | 'schedule' | 'memory' | 'browser' | 'page' | 'app'
const OWN_PICTURES: [Picture, RegExp][] = [
  ['browser', /^mcp__nexus_browser__|__browser_/],
  ['command', /terminal/],
  ['schedule', /schedule/i],
  ['memory', /memory|remember|recall|forget/i],
  ['page', /page/i],
  ['sessions', /session|message|inbox|worker|report/i],
]
export function pictureOf(name: string, input?: Record<string, unknown>): Picture {
  const kind = toolKind(name)
  if (kind === 'write') return 'edit'
  if (kind === 'find') return 'search'
  if (kind === 'setup') return 'command'
  if (!isOwnCall(name, input)) return kind
  const about = name.endsWith('do_app_action') && typeof input?.id === 'string' ? input.id : name
  return OWN_PICTURES.find(([, shape]) => shape.test(about))?.[0] ?? 'app'
}

/** What a call is about is in `input.input` when it goes through Nexus's own connector tools. */
export const askedOf = (name: string, input: Record<string, unknown>) => (/connector$/i.test(name) && input.input && typeof input.input === 'object' ? (input.input as Record<string, unknown>) : input)

/** What says what a call to a service is about, best first. */
const ABOUT = ['title', 'name', 'subject', 'query', 'q', 'channel', 'repo', 'repository', 'url', 'path', 'identifier', 'id', 'text']
/** An id that only a program reads. */
const OPAQUE = /^(?=.*\d)[A-Za-z0-9_-]{9,}$/
/** What a call to a service is about, for people: a title or a name, never an id that says nothing. */
export function serviceTarget(input: Record<string, unknown>): string {
  const all = input.args && typeof input.args === 'object' ? { ...input, id: undefined, ...(input.args as Record<string, unknown>) } : input
  const said = ABOUT.map((key) => all[key]).find((value): value is string => typeof value === 'string' && !!value.trim() && !OPAQUE.test(value))
  return toolTarget(said ? { command: said } : { ...all, command: undefined })
}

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
