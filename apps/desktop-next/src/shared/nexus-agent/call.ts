import { actKey } from '../idempotency'
import { parseFrame } from '../rest/board/frame'

// One call to the agent service, with the person's token. It uses only `fetch`, so it runs in the host process, in a
// browser on the fake, and on a server that relays for a page (docs/WEB.md).

export interface AgentAnswer {
  /** 0: the service was not reached, or the answer broke off. */
  status: number
  body: unknown
  /** How far the service's clock is ahead of this computer's, in ms. */
  ahead?: number
}
export interface AskOptions {
  /** The Idempotency-Key: the service does the same key once. */
  key?: string
  signal?: AbortSignal
  /** With it the answer is a stream, and each of its events comes here. The last one is `done` or `error`. */
  onEvent?(event: string, data: unknown): void
}
export type AgentCall = (method: string, path: string, body?: unknown, options?: AskOptions) => Promise<AgentAnswer>

export interface AgentTarget {
  /** What stands before `/agent/…`. */
  base: string
  token: string | null
  client: string
  /** On the website: whose page asks. */
  named?: Record<string, string>
  /** Hears each refusal: it may say that the sign-in no longer counts. */
  heard?(status: number, code: string): void
}

const PLAIN_MS = 20_000
/** The service ends an answer at 110 s by itself. */
const STREAM_MS = 125_000

/** `target` is asked for each call. Undefined: there is no agent service for this person, so nothing goes out. */
export const agentCall =
  (target: () => AgentTarget | undefined, send: typeof fetch = (...args) => fetch(...args)): AgentCall =>
  async (method, path, body, { key, signal, onEvent } = {}) => {
    const to = target()
    if (!to) return { status: 503, body: { error: 'agents_api_unconfigured' } }
    // Gateway stands before the service for some, and refuses a POST without one (idempotency.ts).
    const act = key ?? actKey(method, `/v1${path}`, body)
    const limit = AbortSignal.timeout(onEvent ? STREAM_MS : PLAIN_MS)
    try {
      const response = await send(`${to.base}${path}`, {
        method,
        headers: {
          accept: onEvent ? 'text/event-stream' : 'application/json',
          ...to.named,
          'x-nexus-client': to.client,
          ...(body !== undefined && { 'content-type': 'application/json' }),
          ...(act && { 'idempotency-key': act }),
          ...(to.token && { authorization: `Bearer ${to.token}` }),
        },
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: signal ? AbortSignal.any([signal, limit]) : limit,
        cache: 'no-store',
        // The token goes to this address and to no other.
        redirect: 'error',
      })
      const ahead = Date.parse(response.headers.get('date') ?? '') - Date.now()
      const clock = Number.isNaN(ahead) ? {} : { ahead }
      // The service answers some questions at once, as plain JSON.
      if (onEvent && response.ok && response.body && response.headers.get('content-type')?.startsWith('text/event-stream')) {
        await readStream(response.body, onEvent)
        return { status: response.status, body: null, ...clock }
      }
      const text = await response.text()
      const answer = { status: response.status, body: text ? parsed(text) : null, ...clock }
      if (!response.ok) to.heard?.(response.status, refusalOf(answer).code)
      return answer
    } catch {
      return { status: 0, body: null }
    }
  }

const parsed = (text: string): unknown => {
  try {
    return JSON.parse(text)
  } catch {
    return null
  }
}

async function readStream(stream: ReadableStream<Uint8Array>, onEvent: (event: string, data: unknown) => void) {
  const reader = stream.getReader()
  const decoder = new TextDecoder()
  let text = ''
  const take = () => {
    for (let end = /\r?\n\r?\n/.exec(text); end; end = /\r?\n\r?\n/.exec(text)) {
      const { event, data } = parseFrame(text.slice(0, end.index))
      text = text.slice(end.index + end[0].length)
      const read = data ? parsed(data) : null
      if (event && read) onEvent(event, read)
    }
  }
  for (;;) {
    const { done, value } = await reader.read()
    text += done ? `${decoder.decode()}\n\n` : decoder.decode(value, { stream: true })
    take()
    if (done) return
  }
}

/** The service's refusals are `{error, detail}`, and Gateway's own are `{error: {code, message}}`. */
export function refusalOf({ status, body }: AgentAnswer): { code: string; words: string } {
  const { error, detail } = (body ?? {}) as { error?: string | { code?: string; message?: string }; detail?: string }
  const code = (typeof error === 'string' ? error : error?.code) ?? ''
  const said = detail || (typeof error === 'object' ? error?.message : '') || ''
  const words = () => {
    if (status === 0 || code === 'agents_api_unreachable') return "Nexus couldn't be reached. Try again in a moment."
    if (code === 'agents_api_unconfigured') return "This app isn't connected to the agent service."
    if (status === 401) return 'Your sign-in ended. Sign in again, then ask again.'
    if (status === 409 && code === 'paused') return said || 'Nexus is paused. Start it again in Settings, under Approvals and memory.'
    if (status === 429) return 'Too many questions at once. Wait a moment, then ask again.'
    if (status === 504) return 'The answer took too long. It may still be billed. Ask again to get a new one.'
    return said || "Nexus didn't answer. Try again in a moment."
  }
  return { code, words: words() }
}
