import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { list, obj, seg, str } from './read'

// An incognito chat in Nexus Cloud. Gateway keeps no words of it: each message carries the turns before it, and the
// chat's row goes when it closes. The words stay in the window that shows it (features/incognito).

export type Said = { role: 'user' | 'assistant'; content: string }
/** What the organization lets: no toggle, a toggle, or every new chat incognito. */
export type Policy = 'off' | 'allowed' | 'required'

declare module './api' {
  interface RestApi {
    /** Null when Gateway does not say: the toggle stays away. */
    'incognito.policy': { params: void; result: Policy | null }
    /** Answers the new chat's id. */
    'incognito.start': { params: { model?: string }; result: string }
    'incognito.send': { params: { session: string; content: string; model?: string; history: Said[] }; result: string }
    'incognito.end': { params: { session: string }; result: void }
  }
}

/** Gateway reads at most this many turns before the message. */
export const HISTORY = 100

export const startBody = (model?: string) => ({ incognito: true, ...(model ? { model } : {}) })

/** The turns before the message, oldest first, the last 100 only. A chat that is not incognito sends none. */
export function sendBody(content: string, history: Said[], incognito: boolean, model?: string) {
  return { content, stream: false, ...(model ? { model } : {}), ...(incognito ? { history: history.slice(-HISTORY) } : {}) }
}

/** The organization's `incognito` setting. Null when Gateway does not report it, or says something else. */
export function policyOf(settings: unknown): Policy | null {
  const said = str(obj(settings).incognito)
  return said === 'off' || said === 'allowed' || said === 'required' ? said : null
}

/** The organization's change of the setting, for `org.setSetting`. */
export const policyChange = (value: Policy) => ({ name: 'incognito', value })

/** Gateway's refusals, in the words of the chat. */
export function refusalOf(error: unknown): unknown {
  if (!(error instanceof GatewayError)) return error
  if (error.code === 'incognito_off') return new Error('Your organization turned incognito chats off.')
  if (error.code === 'incognito_no_zdr_host') return new Error('No zero-retention host runs this model. Choose another model.')
  return error
}

const chat = (session: string) => `/v1/chat/sessions/${seg(session)}`

export default defineRest<'incognito'>({
  'incognito.policy': async (_params, rest) => policyOf(await rest.shared('/v1/orgs/settings')),
  'incognito.start': async ({ model }, rest) => {
    const { id } = await rest.post<{ id?: unknown }>('/v1/chat/sessions', startBody(model)).catch((error) => Promise.reject(refusalOf(error)))
    if (typeof id !== 'string' || !id) throw new Error("Couldn't start the chat. Try again.")
    return id
  },
  'incognito.send': async ({ session, content, model, history }, rest) => {
    const answer = await rest.post(`${chat(session)}/messages`, sendBody(content, history, true, model)).catch((error) => Promise.reject(refusalOf(error)))
    const said = list(answer, 'messages').filter((one) => one.role === 'assistant')
    return str(said.at(-1)?.content)
  },
  'incognito.end': async ({ session }, rest) => void (await rest.delete(chat(session))),
})
