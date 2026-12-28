import { defineLater } from './api'

export interface Client {
  id: string
  name: string
  scopes: string[]
  revoked: string
  reason: string
  rate?: number
  concurrent?: number
}
declare module './api' {
  interface RestApi {
    'developer.list': { params: void; result: { clients: Client[]; scopes: string[] } | null }
    'developer.register': { params: { name: string; allowedScopes: string[] }; result: Client }
    'developer.revoke': { params: { id: string }; result: Client }
  }
}

export default defineLater<'developer'>({ 'developer.list': true, 'developer.register': true, 'developer.revoke': true }, async () => (await import('./developer/calls')).default)
