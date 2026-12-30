import { defineLater } from './api'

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

export default defineLater<'instructions'>({ 'instructions.get': true, 'instructions.set': true }, async () => (await import('./instructions/calls')).default)
