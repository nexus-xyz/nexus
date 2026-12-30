import type { EventBody, StoredEvent } from '../nexus-kit/protocol/types'
import { list, num, obj, type Obj, str } from '../rest/read'

// The messages of a chat with no project as a session's events: what Gateway's own socket makes of them
// (core_socket/chats/render.rs), as far as REST tells it.

const event = (kind: string, more: object): EventBody => ({ kind, ...more }) as EventBody
/** What a chat's stored answer says when its reader left or a person stopped it. */
const STOPPED = 'the stream was closed before the answer finished'

function endOf(answer: Obj): 'completed' | 'interrupted' | 'error' {
  if (answer.status === 'complete') return 'completed'
  return str(obj(answer.error).message) === STOPPED ? 'interrupted' : 'error'
}

/** Why it failed. The words of a failed provider are for a log: they can be a page of its proxy. */
function failure(answer: Obj): string | null {
  if (endOf(answer) !== 'error') return null
  const error = obj(answer.error)
  return (num(error.status) ?? 500) >= 500 ? 'The model could not answer.' : str(error.message) || 'The answer failed.'
}

/** The tools an answer used, in the words of the events. What they brought is not kept, but for what is here. */
function toolsOf(answer: Obj): { name: string; input: object; output: string; truncated: boolean }[] {
  const sources = list(answer.sources)
  const page = obj(answer.page)
  return [
    ...list(answer.connectors).map(({ connector, operation, input }) => ({ name: 'read_connector', input: { connector, operation, input }, output: '', truncated: true })),
    ...list(answer.skills).map(({ name }) => ({ name: 'load_skill', input: { name }, output: '', truncated: true })),
    ...[...new Set(sources.map((one) => str(one.query)))].map((query) => ({
      name: 'web_search',
      input: { query },
      output: sources.filter((one) => str(one.query) === query).map((one) => `${str(one.title)}\n${str(one.url)}`).join('\n\n'),
      truncated: true,
    })),
    ...(str(page.pageId) ? [{ name: 'write_page', input: { title: str(page.title), format: str(page.format) }, output: JSON.stringify({ pageId: page.pageId, version: page.version }), truncated: false }] : []),
  ]
}

/** `messages`: oldest first. What a rewind took back is left out. */
export function eventsOfChat(messages: readonly Obj[]): StoredEvent[] {
  const events: StoredEvent[] = []
  let turn: { id: string; at: string } | undefined
  let at = ''
  const add = (body: EventBody) => void events.push({ seq: events.length + 1, at, turn: turn?.id ?? null, event: body })
  const end = (status: string, more: object = {}) => {
    if (!turn) return
    add(event('turnEnd', { turnId: turn.id, status, costUsd: null, durationMs: Math.max(0, Date.parse(at) - Date.parse(turn.at)), error: null, ...more }))
    turn = undefined
  }
  for (const message of messages) {
    if (message.rewound === true || Number.isNaN(Date.parse(str(message.createdAt)))) continue
    const id = str(message.id)
    if (message.role === 'user') {
      // The one before it never got an answer.
      end('interrupted')
      at = str(message.createdAt)
      turn = { id: `turn_${id}`, at }
      // The message goes first, as an engine logs it: one after the start is a message that waits.
      add(event('user', { text: str(message.content) }))
      add(event('turnStart', { turnId: turn.id }))
      const files = list(message.attachments).map((file) => str(file.name) || str(file.kind) || 'a file')
      if (files.length) add(event('notice', { text: `Attached: ${files.join(', ')}` }))
      continue
    }
    at = str(message.createdAt)
    toolsOf(message).forEach(({ name, input, output, truncated }, n) => {
      add(event('tool', { id: `${id}:${n}`, name, input, parent: null }))
      add(event('toolResult', { id: `${id}:${n}`, output, isError: false, truncated }))
    })
    // A refused answer's content is the refusal again: no model said it.
    if (str(message.content) && message.status !== 'refused') add(event('text', { id: `${id}:text`, text: str(message.content), parent: null }))
    const error = failure(message)
    if (error) add(event('error', { text: error, detail: null }))
    end(endOf(message), { costUsd: num(message.costUsd) ?? null, error })
  }
  end('interrupted')
  return events
}
