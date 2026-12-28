import type { AuthState } from './auth'
import type { LocalView } from './local'

/** Why cloud sessions can only be read in this app: Gateway does not serve them live to anybody yet (`server`), or not
 *  to the organization of now (`org`). */
export type CloudOff = 'server' | 'org' | false

/** The window's first read after it connects: everything it needs to draw the right screen at once. */
export interface HostState {
  auth: AuthState
  local: LocalView
  /** The Gateway this app talks to, signed in or not. */
  gateway?: string
  cloudOff?: CloudOff
}

export interface HostStateApi {
  'host.state': { params: void; result: HostState }
  /** Whether somebody looks at this window. Said once a minute, and when it is hidden, while cloud sessions come over REST. */
  'host.looked': { params: { looks: boolean }; result: void }
}

export interface HostStateEvents {
  'cloud.off': CloudOff
}
