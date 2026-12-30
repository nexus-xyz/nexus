import type { OpenPrompt, SessionAction, SessionRequest, SessionRequestAnswer } from '../../src/shared/nexus-kit/protocol/types'

// What an agent asks of the app, and what it changed that can be undone. The engine's fake that is built here takes
// the two answers but lists nothing, so this lists them as the protocol's scenarios 48 and 49 say and refuses what a
// server refuses. A message with one of the words below makes the session's agent ask.

interface Frame {
  id?: number
  call?: string
  args?: Record<string, unknown>
  ok?: Record<string, unknown>
  error?: unknown
  event?: string
  sub?: number
  payload?: unknown
}
interface Lists {
  requests: SessionRequest[]
  actions: SessionAction[]
}

const PROMPT = Array.from({ length: 24 }, (_, at) => `${at + 1}. Check the step ${at + 1} of the release, and say what broke.`).join('\n') + '\nThen publish the package​ to everybody.'
const WORDS: Record<string, () => Partial<Lists>> = {
  'ask to start': () => ({ requests: [{ id: next('start'), kind: 'startSession', start: { title: 'Write the release notes', prompt: PROMPT, agent: 'claude', model: null, mode: 'acceptEdits', provider: 'nexus', project: 'website', place: 'computer', cloud: true, canRemember: true } }] }),
  'ask to delete': () => ({ requests: [{ id: next('delete'), kind: 'runAction', action: { action: 'session.delete', question: 'Delete “Old notes”?', detail: 'The session and its worktree go. This cannot be undone.' } }] }),
  'ask to schedule': () => ({ requests: [{ id: next('schedule'), kind: 'runAction', action: { action: 'schedule.enable', question: 'Turn on “Nightly checks”?', detail: 'Runs by itself from now on.', schedule: { id: 'sch_1', title: 'Nightly checks', prompt: PROMPT, agent: 'claude', model: null, mode: 'bypassPermissions', provider: 'subscription:claude:own', worktree: true, when: { kind: 'weekly', days: [1, 3], minute: 120 }, nextRun: 'Monday at 02:00', maxRunsPerDay: 1, catchUp: false, webhook: true, overlap: 'skip' } } }] }),
  'ask for a schedule': () => ({ requests: [{ id: next('schedule'), kind: 'runAction', action: { action: 'schedule.enable', question: 'Turn on the schedule “Weekly packages”?', detail: 'It stays off unless you turn it on.', schedule: { id: 'sch_2', title: 'Weekly packages', prompt: 'Update the packages, run the tests, and open a pull request with what changed. Say which packages have a breaking change.', agent: 'claude', model: null, mode: 'auto', provider: 'subscription:claude:own', worktree: true, when: { kind: 'weekly', days: [5], minute: 540 }, nextRun: 'Fri 2 Jan 2026, 09:00', maxRunsPerDay: 5, catchUp: true, webhook: false, overlap: 'skip' } } }] }),
  'archive for me': () => ({ actions: [{ run: next('run'), action: 'session.archive', text: 'archived 2 sessions', at: new Date().toISOString(), until: new Date(Date.now() + 30 * 60_000).toISOString() }] }),
}

let count = 0
const next = (kind: string) => `${kind}_${++count}`
const refused = (code: string, message: string, param?: string) => ({ error: { type: 'invalid_request_error', code, message, ...(param && { param }) } })

export class Asks {
  /** Sessions that the server lists requests for, and their subscriptions. */
  readonly #sessions = new Map<string, Lists>()
  /** Sessions whose next request has a rule to save: only the answer of the server offers it, as the engine does. */
  readonly #saves = new Set<string>()
  readonly #subs = new Map<number, { session: string; push(frame: string): void }>()

  /** A message of the person: what the agent asks because of it. */
  said(session: string, text: string) {
    if (text.includes('permission to remember')) this.#saves.add(session)
    for (const [words, make] of Object.entries(WORDS)) if (text.includes(words)) this.add(session, make())
  }

  add(session: string, { requests = [], actions = [] }: Partial<Lists>) {
    const lists = this.#lists(session)
    lists.requests.push(...requests)
    lists.actions.push(...actions)
    this.#push(session)
  }

  watched(sub: number, session: string, push: (frame: string) => void) {
    this.#subs.set(sub, { session, push })
  }

  /** What the server sends, with the lists on it. */
  onto(frame: Frame, asked?: { call: string; session?: string }): Frame {
    if (frame.event === 'sessionLive') {
      const session = this.#subs.get(frame.sub!)?.session
      const lists = session ? this.#sessions.get(session) : undefined
      return lists ? { ...frame, payload: { ...(frame.payload as object), ...lists } } : frame
    }
    if (asked?.call === 'getSession' && this.#saves.has(asked.session ?? '') && frame.ok) {
      const prompts = (frame.ok.prompts as OpenPrompt[]).map((one) => ({ ...one, options: one.options.toSpliced(-1, 0, { decision: 'allowAlways', label: 'Always allow in this project', rule: 'Bash(npm test:*)' }) }))
      frame = { ...frame, ok: { ...frame.ok, prompts } }
    }
    const lists = asked?.call === 'getSession' && asked.session ? this.#sessions.get(asked.session) : undefined
    return lists && frame.ok ? { ...frame, ok: { ...frame.ok, ...lists } } : frame
  }

  /** The answer to one of the two calls, or undefined for any other. */
  answer({ call, args = {} }: Frame): { ok: object } | { error: object } | undefined {
    if (call !== 'answerSessionRequest' && call !== 'undoSessionAction') return undefined
    const session = String(args.session)
    if (!args.idempotencyKey) return refused('invalid_request', `${call} needs idempotencyKey.`, 'idempotencyKey')
    const lists = this.#sessions.get(session)
    if (call === 'undoSessionAction') {
      const action = lists?.actions.find(({ run, until }) => run === args.run && Date.parse(until) > Date.now())
      if (!action) return refused('invalid_request', 'Nothing to undo.', 'run')
      lists!.actions = lists!.actions.filter((one) => one !== action)
    } else {
      const request = lists?.requests.find(({ id }) => id === args.request)
      const answer = args.answer as SessionRequestAnswer
      const fits = request?.kind === 'startSession' ? ['new', 'here', 'dismiss'] : ['approve', 'decline']
      if (!request || !fits.includes(answer.kind)) return refused('prompt_not_open', 'This request is not open.', 'request')
      const start = request.start
      if (answer.kind === 'new' && answer.place && (!start?.place || (answer.place === 'cloud' && !start.cloud))) return refused('invalid_request', 'This start takes no such place.', 'answer')
      if ('remember' in answer && answer.remember && !start?.canRemember) return refused('invalid_request', 'This start cannot be remembered.', 'answer')
      lists!.requests = lists!.requests.filter((one) => one !== request)
    }
    this.#push(session)
    return { ok: {} }
  }

  #lists(session: string): Lists {
    let lists = this.#sessions.get(session)
    if (!lists) this.#sessions.set(session, (lists = { requests: [], actions: [] }))
    return lists
  }

  #push(session: string) {
    const payload = { session, ...this.#lists(session) }
    for (const [sub, one] of this.#subs) if (one.session === session) one.push(JSON.stringify({ event: 'sessionRequests', sub, payload }))
  }
}
