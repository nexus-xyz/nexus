import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Auth } from './auth'
import { devicePublic } from './deviceKey'
import type { LocalService } from './local'
import { oldKeyStore, readDirectory, registersAlone, Remote, setupWaits } from './remote'

const kept = new Map<string, string>()
vi.mock('./log', () => ({ log() {} }))
vi.mock('./lastAccount', () => ({ signedInAt: () => null }))
vi.mock('./tokens', () => ({
  getDeviceSecret: async (gateway: string) => kept.get(gateway) ?? null,
  setDeviceSecret: async (gateway: string, secret: string) => void kept.set(gateway, secret),
}))

const GATEWAY = 'https://gateway.test'
/** The shared vector of crates/nexus-client/tests/e2e-vectors.json. */
const OLD = Buffer.from(Array.from({ length: 64 }, (_, i) => (i < 32 ? 0xc0 + i : 0x40 + i - 32))).toString('base64url')

interface Device {
  id: string
  encryptionKey: string
  signingKey: string
  state: string
}

/** A Gateway with the person's devices, and an engine that keeps the key it is handed. */
function world(trust: 'gateway' | 'approvals', devices: Device[] = [], engine: { old?: boolean; control?: unknown } = {}) {
  const posted: { name: string; encryptionKey: string; signingKey: string }[] = []
  const handed: (string | null)[] = []
  /** For how long each read of the devices may be an old one. */
  const held: number[] = []
  const gateway = {
    base: GATEWAY,
    get: async () => ({ trust, devices }),
    shared: async (_path: string, maxAge: number) => (held.push(maxAge), { trust, devices }),
    post: async (_path: string, body: (typeof posted)[number]) => {
      posted.push(body)
      devices.push({ id: `d${devices.length}`, encryptionKey: body.encryptionKey, signingKey: body.signingKey, state: trust === 'gateway' ? 'trusted' : 'pending' })
      return {}
    },
  }
  const auth = { gateway, engineSignIn: () => ({ gateway: GATEWAY, token: 't', org: 'o', person: 'p' }) } as unknown as Auth
  const local = {
    view: { state: 'ready' },
    v1: async (call: string, args: { deviceKey?: string | null }) => {
      if (call === 'wb_code_control') return engine.control ?? null
      if (call !== 'host_device_key') return null
      if (engine.old) throw new Error('Unknown command host_device_key.')
      handed.push(args.deviceKey ?? null)
      return null
    },
  } as unknown as LocalService
  return { posted, handed, held, devices, auth, local }
}
const trusted = (id: string): Device => ({ id, encryptionKey: `e-${id}`, signingKey: `s-${id}`, state: 'trusted' })

beforeEach(() => kept.clear())

describe("the person's devices", () => {
  it('keeps only rows with keys, and trusts approvals unless Gateway says otherwise', () => {
    expect(readDirectory({ devices: [{ id: 'a', encryptionKey: 'e', signingKey: 's', state: 'trusted' }, { id: 'b' }] })).toEqual({
      trust: 'approvals',
      devices: [{ id: 'a', name: '', encryptionKey: 'e', signingKey: 's', state: 'trusted', createdAt: '' }],
    })
    expect(readDirectory(null)).toEqual({ trust: 'approvals', devices: [] })
  })
  it('lets a computer join by itself only under Gateway trust or as the first device', () => {
    expect(registersAlone(readDirectory({ trust: 'gateway', devices: [trusted('a')] }))).toBe(true)
    expect(registersAlone(readDirectory({ devices: [] }))).toBe(true)
    expect(registersAlone(readDirectory({ devices: [trusted('a')] }))).toBe(false)
  })
})

describe('this computer after a sign-in', () => {
  it('as the first device, joins and hands the engine its key', async () => {
    const one = world('approvals')
    await new Remote(one.auth, one.local).signedIn()
    expect(one.posted).toHaveLength(1)
    expect(one.handed).toEqual([kept.get(GATEWAY)])
    expect(devicePublic(kept.get(GATEWAY)!)?.encryptionKey).toBe(one.posted[0]!.encryptionKey)
  })
  it('where another device must say yes, waits for "Request approval"', async () => {
    const one = world('approvals', [trusted('phone')])
    const remote = new Remote(one.auth, one.local)
    await remote.signedIn()
    expect(one.posted).toEqual([])
    expect(one.handed).toEqual([null])
    const view = await remote.requestApproval()
    expect(one.posted).toHaveLength(1)
    expect(one.handed.at(-1)).toBe(kept.get(GATEWAY))
    expect(view.device.state).toBe('pending')
  })
  it("keeps the replaced app's key, so the person's devices still know this computer", async () => {
    const keys = devicePublic(OLD)!
    const one = world('approvals', [trusted('phone'), { id: 'me', ...keys, state: 'trusted' }])
    await new Remote(one.auth, one.local, async () => OLD).signedIn()
    expect(one.posted).toEqual([])
    expect(one.handed).toEqual([OLD])
    expect(kept.get(GATEWAY)).toBe(OLD)
  })
  it('asks for an update when the engine is older than the call', async () => {
    const one = world('gateway', [], { old: true })
    const remote = new Remote(one.auth, one.local)
    await remote.signedIn()
    expect((await remote.view()).blocked).toBe('update')
  })
  it('reads the devices anew only while it waits for a yes, or a device that is not in the list asks', async () => {
    const minute = 60_000
    const reads = async (state: string, control?: unknown) => {
      kept.set(GATEWAY, OLD)
      const one = world('approvals', [trusted('phone'), { id: 'me', ...devicePublic(OLD)!, state }], { control })
      await new Remote(one.auth, one.local).view()
      return one.held
    }
    const calm = await reads('trusted', { asks: [{ deviceId: 'phone', askedAt: 1 }] })
    expect(calm).toHaveLength(1)
    expect(calm[0]).toBeGreaterThan(minute)
    expect((await reads('pending')).at(-1)).toBeLessThan(minute)
    expect((await reads('trusted', { asks: [{ deviceId: 'new phone', askedAt: 1 }] })).at(-1)).toBeLessThan(minute)
  })
  it('does not ask again with each look of the page when the devices cannot be read', async () => {
    const one = world('approvals', [trusted('phone')])
    let asks = 0
    Object.assign(one.auth.gateway, { shared: async () => (asks++, Promise.reject(new Error('Away.'))) })
    const remote = new Remote(one.auth, one.local)
    for (let look = 0; look < 3; look++) await remote.view()
    expect(asks).toBe(1)
  })
})

describe("this computer's approver", () => {
  const APPROVER = { id: 'phone', name: 'iPhone', code: 'K7QH2MZP4XWDJRTA' }
  /** An engine whose approver waits for the person until `confirmed`, and that takes the older app's confirmation when it has one. */
  function engine(older: { confirmed: boolean } | null) {
    const calls: [string, unknown][] = []
    let confirmed = false
    const local = {
      view: { state: 'ready' },
      v1: async (call: string, args: unknown) => {
        calls.push([call, args])
        if (call === 'host_device_standing') return { offered: 'approvals', followed: 'approvals', approver: { state: confirmed ? 'confirmed' : 'unconfirmed', ...APPROVER } }
        if (call === 'host_device_carry_approver') return older?.confirmed ? ((confirmed = true), APPROVER) : null
        if (call === 'host_device_confirm_approver') return (confirmed = true), APPROVER
        return null
      },
    } as unknown as LocalService
    return { local, calls, count: (call: string) => calls.filter(([name]) => name === call).length }
  }

  it("comes over from the older app's store when the engine has none, once for the sign-in", async () => {
    const one = world('approvals', [trusted('phone')])
    const core = engine({ confirmed: true })
    const remote = new Remote(one.auth, core.local, undefined, undefined, () => oldKeyStore('/older'))
    const view = await remote.view()
    expect(view.setup?.approver.state).toBe('confirmed')
    expect(core.calls).toContainEqual(['host_device_carry_approver', { from: '/older/session-sync-keys.sqlite3' }])
  })
  it('asks the person by its code when nothing comes over, and looks only once', async () => {
    const one = world('approvals', [trusted('phone')])
    const core = engine({ confirmed: false })
    const remote = new Remote(one.auth, core.local, undefined, undefined, () => oldKeyStore('/older'))
    expect((await remote.view()).setup?.approver).toEqual({ state: 'unconfirmed', ...APPROVER })
    expect((await remote.confirmApprover('phone')).setup?.approver.state).toBe('confirmed')
    expect(core.count('host_device_carry_approver')).toBe(1)
  })
  it('never looks for a store without an older app', async () => {
    const one = world('approvals', [trusted('phone')])
    const core = engine({ confirmed: true })
    expect((await new Remote(one.auth, core.local).view()).setup?.approver.state).toBe('unconfirmed')
    expect(core.count('host_device_carry_approver')).toBe(0)
  })
  it('reads the setup again only after a while, sooner while it waits for the person', async () => {
    const one = world('approvals', [trusted('phone')])
    const core = engine(null)
    const remote = new Remote(one.auth, core.local)
    await remote.view()
    await remote.view()
    expect(core.count('host_device_standing')).toBe(1)
    expect(setupWaits({ offered: 'gateway', followed: 'approvals', approver: { state: 'root' } })).toBe(true)
    expect(setupWaits({ offered: 'gateway', followed: 'gateway', approver: { state: 'root' } })).toBe(false)
    expect(setupWaits({ offered: 'approvals', followed: 'approvals', approver: { state: 'confirmed', ...APPROVER } })).toBe(false)
  })
})
