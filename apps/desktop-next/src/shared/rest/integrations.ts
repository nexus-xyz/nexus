import { defineLater } from './api'

export type Vendor = 'slack' | 'linear'
export interface Grant {
  module: string
  connector: string
  actions: string[]
}
export interface Grants {
  modules: { id: string; name: string }[]
  available: Record<string, string[]>
  held: { module: string; connector: string; action: string }[]
}

declare module './api' {
  interface RestApi {
    'integrations.list': { params: { vendor: Vendor }; result: { id: string; name: string; pending: boolean }[] | null }
    'integrations.start': { params: { vendor: Vendor }; result: string }
    'integrations.remove': { params: { vendor: Vendor; id: string }; result: void }
    'integrations.grants': { params: void; result: Grants | null }
    'integrations.change': { params: Grant & { before: string[] }; result: void }
  }
}

export default defineLater<'integrations'>({
  'integrations.list': true, 'integrations.start': true, 'integrations.remove': true,
  'integrations.grants': true, 'integrations.change': true,
}, async () => (await import('./integrations/calls')).default)
