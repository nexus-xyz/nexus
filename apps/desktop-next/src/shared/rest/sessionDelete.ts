import { defineRest } from './api'
import { obj, seg } from './read'

// Whether Gateway deletes a cloud session with everything that it stores of it. One from before that deletes the machine
// and keeps the history, and says nothing about it.

declare module './api' {
  interface RestApi {
    /** Null: an older Gateway, which keeps a copy of the history. */
    'sessionDelete.can': { params: { session: string }; result: boolean | null }
  }
}

export default defineRest<'sessionDelete'>({
  'sessionDelete.can': async ({ session }, rest) => {
    const { canDelete } = obj(await rest.get(`/v1/sessions/${seg(session)}`))
    return typeof canDelete === 'boolean' ? canDelete : null
  },
})
