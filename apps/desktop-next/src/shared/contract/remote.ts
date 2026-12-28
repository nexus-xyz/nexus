// Remote control: the person's phone, or another of their devices, starts and steers sessions on this computer. The
// engine does the work (crates/nexus-workbench/src/device_link, `wb_code_control` and the calls beside it). The host
// gives it this computer's device key (src/host/remote.ts), and the page asks the person what only they may answer.

/** Why Remote control cannot be set up here now. */
export type RemoteBlock =
  | 'signed-out'
  /** The engine on this computer is not running. */
  | 'engine'
  /** The engine on this computer is too old to take a device key: an update of Nexus brings one that does. */
  | 'update'

/** This computer as one of the person's devices, as Gateway lists it. */
export interface RemoteDevice {
  /** `none`: Gateway does not list this computer. `pending`: it waits for an approval on a trusted device. */
  state: 'none' | 'pending' | 'trusted' | 'revoked' | 'unknown'
  /** The 16 characters the person compares when they approve this computer on another device. Null without a key. */
  code: string | null
  /** `gateway`: a sign-in alone makes a device trusted. `approvals`: a trusted device approves each new one. */
  trust: 'gateway' | 'approvals'
}

/** One of the person's devices that can send this computer commands. */
export interface RemoteController {
  deviceId: string
  connectedHere?: boolean
  /** It can control this computer now. */
  allowed?: boolean
  /** Unix ms. */
  lastUsed?: number
  lastLinked?: number
  browser?: boolean
}

/** A device that asks the person something about this computer. */
export interface RemoteAsk {
  deviceId: string
  name?: string
  browser?: boolean
  /** Unix ms. */
  askedAt: number
}

/** Where the link that phones reach this computer by stands. */
export type RemoteLink = { state: 'off' } | { state: 'connecting' } | { state: 'ready'; phones: number; relay: boolean; direct: boolean } | { state: 'error'; reason: string }

/** The engine's own answer (`wb_code_control`). */
export interface RemoteControlState {
  available: boolean
  enabled: boolean
  reason?: string
  presence?: string
  pairing?: string
  controllers?: RemoteController[]
  /** Devices that ask to control this computer. Empty while Remote control is off. */
  asks?: RemoteAsk[]
  /** Phones that ask to turn Remote control on. Empty while it is on. */
  turnOnAsks?: RemoteAsk[]
  link?: RemoteLink
  /** The person's answer to "Enable Remote control on this computer?". Absent: not asked yet. */
  consent?: boolean
  server?: string
  /** The organization keeps sessions end-to-end encrypted: nothing is asked. Absent until Gateway said. */
  endToEnd?: boolean
  sameNetwork?: boolean
}

export interface RemoteView {
  blocked?: RemoteBlock
  device: RemoteDevice
  /** Null: the engine did not answer. */
  control: RemoteControlState | null
  /** The last sign-in here is recent enough for a yes to "Enable Remote control on this computer?". */
  freshSignIn: boolean
  /** The person's devices by id, as Gateway names them. */
  names: Record<string, string>
}

/** The device whose command this computer last ran in a session, in the last 10 minutes. */
export interface ControlledFrom {
  deviceId: string
  name?: string
  /** Unix ms. */
  at: number
}

export interface RemoteApi {
  /** `devices`: Settings shows them, so Gateway is asked for them too. */
  'remote.view': { params: { devices: boolean }; result: RemoteView }
  'remote.set': { params: { enabled: boolean }; result: RemoteView }
  /** The person's answer to "Enable Remote control on this computer?". */
  'remote.answer': { params: { accept: boolean }; result: RemoteView }
  'remote.sameNetwork': { params: { on: boolean }; result: RemoteView }
  /** About one of the person's devices: `allow` lets it control this computer, `decline` waits a day, `remove` ends it. */
  'remote.controller': { params: { deviceId: string; answer: 'allow' | 'decline' | 'remove' }; result: RemoteView }
  /** "Not now" on a phone's ask to turn Remote control on: that phone's asks wait an hour. */
  'remote.dismiss': { params: { deviceId: string }; result: RemoteView }
  /** This computer asks Gateway to be one of the person's devices, and waits for an approval on a trusted one. */
  'remote.requestApproval': { params: void; result: RemoteView }
  'remote.controlledFrom': { params: { session: string }; result: ControlledFrom | null }
}
