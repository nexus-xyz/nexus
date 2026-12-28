import type { HostApi, OwnMethod } from '@shared/contract'
import type { HostContext } from '../context'

/** Handlers for a set of host methods, typed by the contract: a wrong param or result shape is a type error. */
export type Handlers<K extends OwnMethod> = {
  [M in K]: (params: HostApi[M]['params'], context: HostContext) => Promise<HostApi[M]['result']> | HostApi[M]['result']
}
