import { GatewayError } from '../gateway'
import { defineRest } from './api'
import { list, obj, str } from './read'

// The computers that run the local subsessions a cloud session starts (crates/nexus-client/src/computers.rs,
// crates/nexus-desktop-pages/src/subsessions/default_computer.rs).

export interface LocalComputers {
  computers: { id: string; name: string }[]
  /** Null: ask each time. */
  picked: string | null
}

declare module './api' {
  interface RestApi {
    /** Null: this Gateway has no such choice. */
    'computers.local': { params: void; result: LocalComputers | null }
    'computers.pick': { params: { id: string | null }; result: void }
  }
}

export default defineRest<'computers'>({
  'computers.local': async (_p, rest) => {
    let saved: unknown
    try {
      saved = await rest.get('/v1/computers/default')
    } catch (error) {
      if (error instanceof GatewayError && (error.status === 404 || error.status === 405)) return null
      throw error
    }
    const computers = list(await rest.get('/v1/computers'), 'computers')
      .filter((c) => c.enabled !== false && str(c.computerId))
      .map((c) => ({ id: str(c.computerId), name: str(c.name) }))
      .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()))
    return { computers: computers.filter((c, i) => computers.findIndex((o) => o.id === c.id) === i), picked: str(obj(saved).computerId) || null }
  },
  'computers.pick': async ({ id }, rest) => void (await rest.put('/v1/computers/default', { computerId: id })),
})
