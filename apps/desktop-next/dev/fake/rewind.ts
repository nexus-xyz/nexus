// `rewindSession`, which the engine's fake server does not have. It does what the engine of a computer does
// (nexus-workbench `rewind.rs`): the same refusals, and then one `rewind` event before the message. The replaced
// events stay in the log. It reads the session from the server itself, so it knows it whatever any app has seen.

interface Answer {
  ok?: object
  error?: unknown
}
interface Stored {
  seq: number
  event: { kind: string; before?: number; turn?: number; from?: unknown }
}

export type Ask = (call: string, args: Record<string, unknown>) => Promise<Answer>

const refused = (message: string): Answer => ({ error: { type: 'invalid_request_error', code: 'invalid_request', message } })
/** Keys that already rewound: the same call again changes nothing. */
const done = new Set<string>()

export async function rewind(args: Record<string, unknown>, ask: Ask, emit: (session: string, event: object) => Promise<void>): Promise<Answer> {
  const { session, to, idempotencyKey } = args
  if (typeof session !== 'string' || typeof to !== 'number' || typeof idempotencyKey !== 'string' || !idempotencyKey) return refused('rewindSession needs session, to and idempotencyKey.')
  if (done.has(idempotencyKey)) return { ok: {} }
  const found = await ask('getSession', { session })
  if (found.error) return found
  const { turn, row, prompts } = found.ok as { turn: { state?: string } | null; row: { status?: string }; prompts: unknown[] }
  if (turn?.state === 'running' || row.status === 'running' || prompts.length) return refused('Stop the agent and its background work before rewinding this conversation.')
  const events: Stored[] = []
  for (let head = 1; events.length < head; ) {
    const page = await ask('listSessionEvents', { session, after: events.length })
    if (page.error) return page
    const got = page.ok as { events: Stored[]; head: number }
    if (!got.events.length) break
    events.push(...got.events)
    head = got.head
  }
  const gone = events.flatMap(({ seq, event }) => (event.kind === 'rewind' ? [[event.before! - 1, seq]] : event.kind === 'revert' ? [[event.turn!, seq]] : []))
  const there = events.some(({ seq, event }) => seq === to && event.kind === 'user' && !event.from && !gone.some(([after, end]) => after! < seq && seq < end!))
  if (!there) return refused('This message is no longer part of the conversation.')
  await emit(session, { kind: 'rewind', before: to, cursor: null })
  done.add(idempotencyKey)
  return { ok: {} }
}
