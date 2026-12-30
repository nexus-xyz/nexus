import { agentEnv, askUrl } from '../../agentApi'
import { Gateway, GatewayError } from '../../gateway'
import { defineRest, type Rest } from '../api'
import { parseFrame } from '../board/frame'
import { list, obj, str } from '../read'

/** The agent API's limit on a question. */
const MAX_CHARS = 8_000

/** Not on the website yet: its server takes a question to Nexus only with its conversation. */
const target = (rest: Rest) => (rest instanceof Gateway && !rest.byCookie ? askUrl(rest.base, agentEnv()) : undefined)

/** The agent API's refusals are `{error, detail}`; Gateway's own are `{error: {code, message}}`. */
function refusal(status: number, body: unknown): GatewayError {
  const { error, detail } = obj(body)
  const code = str(typeof error === 'string' ? error : obj(error).code)
  const said = str(detail) || str(obj(error).message)
  const words =
    status === 401
      ? 'Your sign-in ended. Sign in again, then ask again.'
      : status === 429
        ? 'Too many questions at once. Wait a moment, then ask again.'
        : status === 504
          ? 'The answer took too long. Ask again to get a new one.'
          : code === 'agents_api_unreachable'
            ? "Nexus didn't answer. Try again in a moment."
            : said || `Something went wrong (error ${status}). Try again.`
  return new GatewayError(words, status, code || null, null)
}

export default defineRest<'privateAsk'>({
  'privateAsk.available': async (_params, rest) => !!target(rest),
  'privateAsk.ask': async ({ message, conversation }, rest) => {
    const url = target(rest)
    const question = message.trim().slice(0, MAX_CHARS)
    if (!url || !question) throw new Error("Ask Nexus isn't available in this app.")
    ;(rest as Gateway).pass()
    const token = (rest as Gateway).token
    let response: Response
    try {
      response = await fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'text/event-stream', 'idempotency-key': crypto.randomUUID(), ...(token && { authorization: `Bearer ${token}` }) },
        body: JSON.stringify({ message: question, stream: true, ...(conversation && { conversation }) }),
        signal: AbortSignal.timeout(180_000),
        cache: 'no-store',
        redirect: 'error',
      })
    } catch {
      throw new GatewayError("Nexus didn't answer. Try again in a moment.", 0, 'agents_api_unreachable', null)
    }
    if (!response.ok) throw refusal(response.status, await response.json().catch(() => null))
    for (const block of (await response.text()).split(/\r?\n\r?\n/)) {
      const frame = parseFrame(block)
      if (frame.event !== 'done' && frame.event !== 'error') continue
      const data = obj(JSON.parse(frame.data))
      if (frame.event === 'error') throw refusal(Number(data.status) || 502, data)
      const answers = list(data, 'messages').map(obj).filter((one) => one.kind === 'answer')
      return { conversation: str(data.conversation), text: answers.map((one) => str(one.text)).join('\n\n'), model: str(answers.at(-1)?.model) }
    }
    throw new Error('The answer stopped before it finished. Ask again to get a new one.')
  },
})
