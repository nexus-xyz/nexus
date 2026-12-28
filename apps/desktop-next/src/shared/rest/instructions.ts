import { defineRest } from './api'
import { GatewayError } from '../gateway'
import { num, obj, str } from './read'

export interface Instructions {
  text: string
  version: number
}

declare module './api' {
  interface RestApi {
    'instructions.get': { params: void; result: Instructions }
    /** `version` is the one that was read. A newer one on Gateway is not written over. */
    'instructions.set': { params: Instructions; result: Instructions }
  }
}

const read = (answer: unknown): Instructions => ({ text: str(obj(answer).text), version: num(obj(answer).version) ?? 0 })

export default defineRest<'instructions'>({
  'instructions.get': async (_p, rest) => {
    try {
      return read(await rest.get('/v1/agent-instructions'))
    } catch (error) {
      // A Gateway without the routes answers as an unknown path: 404, or 405 where a wider route takes the path.
      if (error instanceof GatewayError && (error.status === 404 || error.status === 405)) throw new Error("Instructions aren't turned on for your account. Ask your admin to turn them on.", { cause: error })
      throw error
    }
  },
  'instructions.set': async ({ text, version }, rest) => {
    if (read(await rest.get('/v1/agent-instructions')).version !== version) throw new Error('These instructions were changed somewhere else. Copy your text, reload, then save again.')
    return read(await rest.put('/v1/agent-instructions', { text }))
  },
})
