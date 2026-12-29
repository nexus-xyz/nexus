import { hostname } from 'node:os'
import { join } from 'node:path'
import type { ControlledFrom, RemoteControlState, RemoteDevice, RemoteSetup, RemoteShown, RemoteView } from '@shared/contract'
import type { Auth } from './auth'
import { devicePublic, newDeviceSecret } from './deviceKey'
import { signedInAt } from './lastAccount'
import type { LocalService } from './local'
import { log } from './log'
import { getDeviceSecret, setDeviceSecret } from './tokens'

// Remote control on this computer (docs/ARCHITECTURE.md, "Remote control"). The engine runs all of it: the link that
// phones reach, the consent, the devices that may control this computer (crates/nexus-workbench/src/device_link). It
// does nothing until it has this computer's device key, which the GPUI app keeps beside its sign-in and hands to the
// engine with each sign-in. Here the host does the same, after each sign-in of the engine (`host_device_key`).
//
// A sign-in is all a person does: this computer registers itself when Gateway trusts a sign-in alone, and when it is the
// person's first device, as the GPUI app does (crates/nexus-desktop-pages/src/devices/sign_in.rs). Otherwise it waits
// for "Request approval", and then for a yes on one of the person's trusted devices.
//
// Under approvals, the person then confirms the approver by its code, and approves their phone by the code it shows.
// The engine keeps the key store for that, and does both (`host_device_*`, crates/nexus-workbench/src/session_sync/
// device_setup.rs). Where this build took the older app's place, the older app's confirmation comes over: the engine
// takes it only when it is this person's, for this same device and for the approver Gateway lists now.

/** A yes to "Enable Remote control on this computer?" needs a sign-in in the last 18 hours (device_link/consent.rs). */
export const FRESH_SIGN_IN_MS = 18 * 60 * 60 * 1000
/** A sign-out waits this long for the engine to take this computer's yes back from Gateway. */
const SIGN_OUT_WAIT_MS = 5_000
/** The person's devices are read again after this long: the page asks every 3 s, and the devices change a few times a year. */
const DEVICES_HELD_MS = 5 * 60_000
/** The same while the list is known to be behind: this computer waits for a yes, or a device it does not have asks. */
const DEVICES_BEHIND_MS = 15_000
/** After a read that failed, the page's next asks do not go out for this long. */
const DEVICES_FAILED_MS = 30_000
/** How often the host reads whether Remote control is on, also with no window open, as the GPUI app does. */
const ON_READ_MS = 15_000
/** How long the engine's read of this computer's trust setup stands: each read asks Gateway for the person's devices. */
const SETUP_HELD_MS = 60_000
/** The same while it needs the person, or could not be read: they may be answering on their other device now. */
const SETUP_BEHIND_MS = 10_000

/** The session sync key store in an app's data folder (`slot::KEYS_FILE`), as the engine takes it to read. */
export const oldKeyStore = (dataDir: string | null) => (dataDir ? join(dataDir, 'session-sync-keys.sqlite3') : null)

/** Whether the setup waits for the person here: a code to confirm, or Gateway's trust to opt in to. */
export const setupWaits = (setup: RemoteSetup) => (setup.followed === 'approvals' && setup.approver.state === 'unconfirmed') || (setup.offered === 'gateway' && setup.followed === 'approvals')

interface Listed {
  id: string
  name: string
  encryptionKey: string
  signingKey: string
  state: string
  createdAt: string
}
interface Directory {
  trust: RemoteDevice['trust']
  devices: Listed[]
}

const text = (value: unknown) => (typeof value === 'string' ? value : '')
export function readDirectory(value: unknown): Directory {
  const body = (typeof value === 'object' && value !== null ? value : {}) as { trust?: unknown; devices?: unknown }
  const devices = (Array.isArray(body.devices) ? body.devices : []).flatMap((one: unknown): Listed[] => {
    const device = (typeof one === 'object' && one !== null ? one : {}) as Record<string, unknown>
    const [id, encryptionKey, signingKey, state] = [text(device.id), text(device.encryptionKey), text(device.signingKey), text(device.state)]
    return id && encryptionKey && signingKey && state ? [{ id, name: text(device.name), encryptionKey, signingKey, state, createdAt: text(device.createdAt) }] : []
  })
  return { trust: body.trust === 'gateway' ? 'gateway' : 'approvals', devices }
}

/** This computer in the list: the newest row with its keys. */
export function thisDevice(devices: Listed[], keys: { encryptionKey: string; signingKey: string }): Listed | undefined {
  return devices.filter((device) => device.encryptionKey === keys.encryptionKey && device.signingKey === keys.signingKey).sort((a, b) => Date.parse(b.createdAt || '0') - Date.parse(a.createdAt || '0'))[0]
}

/** Whether this computer registers by itself: Gateway trusts a sign-in alone, or no device is trusted or revoked yet. */
export const registersAlone = ({ trust, devices }: Directory) => trust === 'gateway' || devices.every((device) => device.state === 'pending')

/** Its name in the person's list of devices, as the GPUI app's (`computer_name::desktop_label`). */
const computerName = () => hostname().replace(/\.local$/, '') || `Nexus for desktop on ${process.platform === 'darwin' ? 'macOS' : process.platform === 'win32' ? 'Windows' : 'Linux'}`

const deviceState = (listed: Listed | undefined): RemoteDevice['state'] => (!listed ? 'none' : listed.state === 'trusted' || listed.state === 'pending' || listed.state === 'revoked' ? listed.state : 'unknown')

export class Remote {
  /** The key the engine has now, for which sign-in. Undefined: none handed since it started. */
  #handed: { secret: string | null; to: string } | undefined
  /** The engine answered `Unknown command`: it is older than `host_device_key`. */
  #engineOld = false
  /** One settling at a time: two would make two keys. */
  #settling: Promise<void> = Promise.resolve()
  /** When the devices could last not be read. */
  #devicesFailed = 0
  /** Remote control is on, as last read, and who hears when that changes. */
  #on = false
  #tellOn?: (on: boolean) => void
  /** The engine's last read of this computer's trust setup, for which sign-in, and when. */
  #setup: { to: string; at: number; setup: RemoteSetup | null } | undefined
  /** The sign-in for which the older app's confirmation was looked for, and needs no other look. */
  #carryLooked: string | undefined

  constructor(
    private readonly auth: Auth,
    private readonly local: LocalService,
    /** The device key of the app whose place this one took (its keychain's `<gateway>#e2e-device`). */
    private readonly oldKey?: (gateway: string) => Promise<string | null>,
    /** When that app last finished a sign-in to `gateway`. */
    private readonly oldSignedInAt?: (gateway: string) => number | null,
    /** That app's session sync key store, where it kept the approver the person confirmed for this computer. */
    private readonly oldKeyStore?: () => string | null,
  ) {}

  /** After each sign-in of the engine: it starts with no key. */
  signedIn = (): Promise<void> => {
    this.#handed = undefined
    this.#engineOld = false
    this.#setup = undefined
    return this.#settle(false)
  }

  /** Before a sign-out, while the token works: Gateway forgets this computer's yes, and the next sign-in asks again. */
  beforeSignOut = async (): Promise<void> => {
    if (this.local.view.state !== 'ready') return
    let timer: NodeJS.Timeout | undefined
    const late = new Promise<void>((resolve) => (timer = setTimeout(resolve, SIGN_OUT_WAIT_MS)))
    await Promise.race([this.local.v1('wb_remote_control_sign_out', {}).catch((error: Error) => log('warn', `Remote control before the sign-out: ${error.message}`)), late])
    clearTimeout(timer)
  }

  #settle(request: boolean): Promise<void> {
    const next = this.#settling.then(() => this.#register(request))
    this.#settling = next.catch((error: Error) => log('warn', `this computer as a device: ${error.message}`))
    return next
  }

  /** The stored key, the older app's, or with `make` a new one. Null: none, or one that is not a key. */
  async #key(gateway: string, make: boolean): Promise<string | null> {
    const kept = await getDeviceSecret(gateway)
    if (kept) {
      // Never made anew in its place: the person's devices know this one.
      if (!devicePublic(kept)) log('warn', 'the saved device key is not one, so Remote control stays off')
      return devicePublic(kept) ? kept : null
    }
    const old = await this.oldKey?.(gateway).catch(() => null)
    const secret = old && devicePublic(old) ? old : make ? newDeviceSecret() : null
    if (secret) await setDeviceSecret(gateway, secret)
    return secret
  }

  async #register(request: boolean) {
    const signIn = this.auth.engineSignIn()
    if (!signIn) return
    const gateway = this.auth.gateway
    const directory = readDirectory(await gateway.get('/v1/devices'))
    let secret = await this.#key(signIn.gateway, request || registersAlone(directory))
    if (secret) {
      let listed = thisDevice(directory.devices, devicePublic(secret)!)
      // Removed from the person's devices, and they ask again: a new key, as "Start again" in the GPUI app.
      if (request && listed?.state === 'revoked') {
        secret = newDeviceSecret()
        await setDeviceSecret(signIn.gateway, secret)
        listed = undefined
      }
      const pending = listed?.state === 'pending'
      // In gateway mode a key left pending from approvals registers again: Gateway trusts the same key now.
      if ((request || registersAlone(directory)) && (!listed || (directory.trust === 'gateway' && pending))) {
        const { encryptionKey, signingKey } = devicePublic(secret)!
        await gateway.post('/v1/devices', { name: computerName(), encryptionKey, signingKey })
      }
    }
    await this.#hand(secret, `${signIn.gateway}|${signIn.org}`)
  }

  /** The engine syncs as this computer with the key; null: it syncs nothing. */
  async #hand(secret: string | null, to: string) {
    if (this.#handed?.secret === secret && this.#handed.to === to) return
    try {
      await this.local.v1('host_device_key', { deviceKey: secret })
      this.#handed = { secret, to }
    } catch (error) {
      if (/^Unknown command/.test((error as Error).message)) this.#engineOld = true
      else throw error
    }
  }

  async #device(control: RemoteControlState | null): Promise<{ device: RemoteDevice; names: Record<string, string> }> {
    const signIn = this.auth.engineSignIn()
    const secret = signIn ? await getDeviceSecret(signIn.gateway).catch(() => null) : null
    const keys = secret ? devicePublic(secret) : null
    const read = async (held: number) => {
      const rests = Date.now() - this.#devicesFailed < DEVICES_FAILED_MS
      const answer = rests ? null : await this.auth.gateway.shared('/v1/devices', held).catch(() => null)
      if (!answer && !rests) this.#devicesFailed = Date.now()
      const directory = readDirectory(answer)
      return { directory, listed: keys ? thisDevice(directory.devices, keys) : undefined, failed: !answer }
    }
    const first = await read(DEVICES_HELD_MS)
    let { directory, listed } = first
    const asked = [...(control?.controllers ?? []), ...(control?.asks ?? []), ...(control?.turnOnAsks ?? [])].map((one) => one.deviceId)
    const waits = !!keys && (!listed || listed.state === 'pending')
    if (!first.failed && (waits || asked.some((id) => !directory.devices.some((one) => one.id === id)))) ({ directory, listed } = await read(DEVICES_BEHIND_MS))
    const names = Object.fromEntries(directory.devices.filter((one) => one.name).map((one) => [one.id, one.name]))
    return { device: { state: deviceState(listed), code: keys?.code ?? null, trust: directory.trust }, names }
  }

  #signedInAt(): number | null {
    const gateway = this.auth.gateway.base
    const at = Math.max(signedInAt(gateway) ?? 0, this.oldSignedInAt?.(gateway) ?? 0)
    return at || null
  }

  async view(): Promise<RemoteView> {
    const blocked = !this.auth.engineSignIn() ? 'signed-out' : this.local.view.state !== 'ready' ? 'engine' : this.#engineOld ? 'update' : undefined
    const control = blocked ? null : await this.local.v1<RemoteControlState>('wb_code_control', {}).catch(() => null)
    const { device, names } = blocked === 'signed-out' ? { device: { state: 'unknown' as const, code: null, trust: 'approvals' as const }, names: {} } : await this.#device(control)
    const setup = blocked ? null : await this.#readSetup()
    this.#noteOn(control)
    const at = this.#signedInAt()
    return { ...(blocked && { blocked }), device, setup, control, freshSignIn: !!at && Date.now() - at < FRESH_SIGN_IN_MS, names }
  }

  /** The engine's read of this computer's trust setup, held a while: each read asks Gateway. */
  async #readSetup(): Promise<RemoteSetup | null> {
    const signIn = this.auth.engineSignIn()
    if (!signIn || this.local.view.state !== 'ready' || this.#engineOld) return null
    const to = `${signIn.gateway}|${signIn.org}`
    const held = this.#setup
    if (held?.to === to && Date.now() - held.at < (!held.setup || setupWaits(held.setup) ? SETUP_BEHIND_MS : SETUP_HELD_MS)) return held.setup
    const read = () => this.local.v1<RemoteSetup>('host_device_standing', {}).catch(() => null)
    let setup = await read()
    if (setup?.approver.state === 'unconfirmed' && setup.followed === 'approvals') {
      if (await this.#carry(to)) setup = await read()
    } else if (setup) this.#carryLooked = to
    this.#setup = { to, at: Date.now(), setup }
    return setup
  }

  /** The older app's confirmation of this computer's approver, when the engine takes it. True: it came over. */
  async #carry(to: string): Promise<boolean> {
    const from = this.oldKeyStore?.()
    if (!from || this.#carryLooked === to) return false
    try {
      const carried = await this.local.v1<RemoteShown | null>('host_device_carry_approver', { from })
      this.#carryLooked = to
      if (carried) log('info', "this computer's approver, confirmed in the older app, came over")
      return !!carried
    } catch (error) {
      // The engine has no session sync yet, or Gateway did not answer: the next read tries again.
      log('warn', `the older app's approver confirmation: ${(error as Error).message}`)
      return false
    }
  }

  /** `tell` hears whether Remote control is on whenever that changes: while it is on, main may keep the computer awake. */
  watchOn(tell: (on: boolean) => void) {
    this.#tellOn = tell
    const read = async () => {
      const signIn = this.auth.engineSignIn()
      const ready = !!signIn && this.local.view.state === 'ready'
      this.#noteOn(ready ? await this.local.v1<RemoteControlState>('wb_code_control', {}).catch(() => null) : null)
      // With no window open too: what the older app confirmed comes over once, and Remote control works.
      if (ready && this.oldKeyStore && this.#carryLooked !== `${signIn.gateway}|${signIn.org}`) await this.#readSetup()
    }
    setInterval(() => void read(), ON_READ_MS).unref()
    void read()
  }

  #noteOn(control: RemoteControlState | null) {
    const on = !!control?.available && !!control.enabled
    if (on === this.#on) return
    this.#on = on
    this.#tellOn?.(on)
  }

  /** One call of the engine's, then how things stand. */
  async #then(call: string, args: Record<string, unknown>): Promise<RemoteView> {
    await this.local.v1(call, args)
    return this.view()
  }

  set = (enabled: boolean) => this.#then('wb_code_control_set', { enabled })
  answer = (accept: boolean) => this.#then('wb_remote_control_answer', { accept, ...(accept && { signedInAt: this.#signedInAt() }) })
  sameNetwork = (on: boolean) => this.#then('wb_same_network_set', { on })
  controller = (deviceId: string, answer: 'allow' | 'decline' | 'remove') => this.#then('wb_controller_answer', { deviceId, answer })
  dismiss = (deviceId: string) => this.#then('wb_remote_control_ask_dismiss', { deviceId })
  requestApproval = async (): Promise<RemoteView> => {
    await this.#settle(true)
    return this.#fresh()
  }
  confirmApprover = async (approverId: string): Promise<RemoteView> => {
    await this.local.v1('host_device_confirm_approver', { approverId })
    return this.#fresh()
  }
  /** Then this computer registers by itself, as under Gateway trust from the start. */
  trustGateway = async (): Promise<RemoteView> => {
    await this.local.v1('host_device_trust_gateway', {})
    await this.#settle(false)
    return this.#fresh()
  }
  approveDevice = async (code: string): Promise<{ view: RemoteView; approved: string }> => {
    const { name } = await this.local.v1<{ name: string }>('host_device_approve', { code })
    return { view: await this.#fresh(), approved: name }
  }
  /** How things stand after a change of trust: the setup is read again. */
  #fresh(): Promise<RemoteView> {
    this.#setup = undefined
    return this.view()
  }
  controlledFrom = (session: string) => this.local.v1<ControlledFrom | null>('wb_control_recent', { threadId: session }).catch(() => null)
}
