import { defineLater } from './api'

export interface Token {
  id: string
  /** `api` is a key somebody made; `cli` and `ui` are sign-ins. */
  kind: string
  prefix: string
  label: string
  createdAt: string
  expiresAt: string
  current: boolean
}

declare module './api' {
  interface RestApi {
    'keys.list': { params: void; result: Token[] }
    /** `secret` is answered once and kept nowhere. */
    'keys.create': { params: { label: string }; result: { token: Token; secret: string } }
    'keys.revoke': { params: { id: string }; result: void }
  }
}

export default defineLater<'keys'>(
  { 'keys.list': true, 'keys.create': true, 'keys.revoke': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./keys/calls')).default,
)
