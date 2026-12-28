import { defineLater } from './api'

/** Who pays for a provider's calls. `none`: the organization has no key of its own. */
export type ProviderKey = 'nexus' | 'none' | 'own' | 'rejected' | 'disabled'

export interface Provider {
  id: string
  name: string
  /** Gateway calls it now. */
  active: boolean
  models: number
  key: ProviderKey
  keyLast4: string
  keyNotice: string
  /** Absent until Gateway says so: the page then shows no switch. */
  enabled?: boolean
}

export interface ProviderList {
  providers: Provider[]
  /** Why the stored keys, or the organization's policy, could not be read. Empty: they were. */
  keysError: string
  policyError: string
}

/** Who serves models, and what they charge beside a model's own two prices. */
export interface Serving {
  id: string
  name: string
  /** `decisions`: it only answers short questions with a fixed set of answers. */
  state: 'active' | 'later' | 'decisions'
  /** The address its calls go to. Empty on an older server. */
  host: string
  /** Undefined: the server does not say. Null: each model has its own, or there is none. */
  cacheRead?: number | null
  cacheWrite?: 'model' | { fiveMinutes: number; oneHour: number }
  searchUsd?: number | null
}

declare module './api' {
  interface RestApi {
    'providers.list': { params: void; result: ProviderList }
    'providers.serving': { params: void; result: Serving[] }
    /** Turns a provider on or off in the organization's policy. */
    'providers.enable': { params: { id: string; on: boolean }; result: void }
    /** The key goes to Gateway once and is never read back. `replace`: a rejected key has its own route. */
    'providers.setKey': { params: { id: string; key: string; replace: boolean }; result: void }
    'providers.removeKey': { params: { id: string }; result: void }
  }
}

export default defineLater<'providers'>(
  { 'providers.list': true, 'providers.serving': true, 'providers.enable': true, 'providers.setKey': true, 'providers.removeKey': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./providers/calls')).default,
)
