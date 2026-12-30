import type { ServerForm } from '../publishServer'
import { defineLater } from './api'

/** What the person published in the catalog, as only they see it. */
export interface Published {
  /** Empty until they choose a handle: there is no link before that. */
  handle: string
  slug: string
  kind: string
  title: string
  unlisted: boolean
  /** Absent on a Gateway that does not count them for the owner. */
  installs?: number
  version?: number
}

declare module './api' {
  interface RestApi {
    /** Null: this Gateway has no catalog. */
    'published.list': { params: void; result: Published[] | null }
    /** `update`: the next version of the one at this address. */
    'published.server': { params: { form: ServerForm; update: boolean }; result: Published }
  }
}

export default defineLater<'published'>({ 'published.list': true, 'published.server': true }, async () => (await import('./published/calls')).default)
