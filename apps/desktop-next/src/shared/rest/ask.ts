import { defineRest } from './api'

// A new chat. The core protocol starts a session in a project only: Gateway's REST API makes the
// empty chat, and its messages go over the core protocol.

declare module './api' {
  interface RestApi {
    /** Answers the new chat's session id. */
    'ask.start': { params: void; result: string }
  }
}

export default defineRest<'ask'>({
  'ask.start': async (_params, rest) => {
    const { id } = await rest.post<{ id?: unknown }>('/v1/chat/sessions', {})
    if (typeof id !== 'string' || !id) throw new Error("Couldn't start the session. Try again.")
    return id
  },
})
