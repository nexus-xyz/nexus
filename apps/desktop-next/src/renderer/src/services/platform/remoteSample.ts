import type { RemoteApi, RemoteSetup, RemoteShown, RemoteView } from '@shared/contract'

// Remote control on the fake.
// Off, as on a new computer. `?remote=phone` has a phone that asks to turn it on, `?remote=pending` is a computer that
// waits for an approval, `?remote=on` is on with a phone, and
// `?remote=older` was turned on before servers kept sessions, `?remote=approver` is on and waits for the person to
// confirm its approver's code (nothing reaches it until then), and `?remote=gateway` is a computer whose Gateway offers
// to vouch for the person's devices. On, a device waits for approval with the code `B3VN 6YQK TDE2 HWLA`.

type Own = { [M in keyof RemoteApi]: (params: RemoteApi[M]['params']) => Promise<RemoteApi[M]['result']> }

const PHONE = 'dev_iphone'
const APPROVER: RemoteShown = { id: PHONE, name: 'iPhone', code: 'K7QH2MZP4XWDJRTA' }
const WAITING_CODE = 'B3VN6YQKTDE2HWLA'

function start(): RemoteView {
  const wanted = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('remote')
  const on = wanted === 'refresh' || wanted === 'requests' || wanted === 'on' || wanted === 'older' || wanted === 'approver'
  const unconfirmed = wanted === 'approver'
  const setup: RemoteSetup = {
    offered: wanted === 'gateway' ? 'gateway' : 'approvals',
    followed: 'approvals',
    approver: wanted === 'pending' ? { state: 'untrusted' } : { state: unconfirmed ? 'unconfirmed' : 'confirmed', ...APPROVER },
  }
  return {
    device: { state: wanted === 'pending' ? 'pending' : 'trusted', code: 'S6324WBKGOCM3TNW', trust: setup.offered },
    setup,
    control: wanted === 'pending' ? { available: false, enabled: false, reason: 'Approve this computer on one of your trusted devices first.' } : {
      available: true,
      enabled: on,
      endToEnd: false,
      ...(wanted === 'phone' && { turnOnAsks: [{ deviceId: PHONE, name: 'iPhone', askedAt: Date.now() }] }),
      ...(on && { consent: wanted === 'older' ? undefined : true, link: { state: 'ready', phones: 1, relay: true, direct: false }, controllers: [{ deviceId: PHONE, allowed: true, lastUsed: Date.now() - 4 * 60_000 }] }),
      ...(wanted === 'requests' && { asks: ['Tablet', 'Laptop'].map((name) => ({ deviceId: name, name, askedAt: Date.now() })) }),
      ...(unconfirmed && {
        presence: "Your phone can't see this computer. Confirm this computer's approver by its code first.",
        link: { state: 'error', reason: 'network' },
        controllers: [],
      }),
    },
    names: { [PHONE]: 'iPhone' },
  }
}

let view: RemoteView | undefined
const now = () => (view ??= start())
const change = (control: Partial<NonNullable<RemoteView['control']>>) => (view = { ...now(), control: { ...now().control!, ...control } })

export const remoteSample: Own = {
  'remote.view': async () => {
    const wanted = new URLSearchParams(location.search).get('remote')
    if (wanted === 'unavailable' || (wanted === 'retry' && !view) || (wanted === 'refresh' && view)) {
      now()
      throw new Error('Could not read devices.')
    }
    return now()
  },
  'remote.set': async ({ enabled }) => change({ enabled, link: enabled ? { state: 'ready', phones: 0, relay: true, direct: false } : { state: 'off' } }),
  'remote.answer': async ({ accept }) => change({ consent: accept, enabled: accept, ...(accept && { turnOnAsks: [], link: { state: 'ready', phones: 0, relay: true, direct: false } }) }),
  'remote.sameNetwork': async ({ on }) => change({ sameNetwork: on }),
  'remote.controller': async ({ deviceId, answer }) => {
    if (answer === 'decline' && deviceId === 'Tablet') await new Promise((resolve) => setTimeout(resolve, 500))
    const asks = (now().control?.asks ?? []).filter((ask) => ask.deviceId !== deviceId)
    const others = (now().control?.controllers ?? []).filter((one) => one.deviceId !== deviceId)
    return change({ asks, controllers: answer === 'decline' ? others : [...others, { deviceId, allowed: answer === 'allow' }] })
  },
  'remote.dismiss': async ({ deviceId }) => change({ turnOnAsks: (now().control?.turnOnAsks ?? []).filter((ask) => ask.deviceId !== deviceId) }),
  'remote.requestApproval': async () => (view = { ...now(), device: { ...now().device, state: 'pending' } }),
  'remote.confirmApprover': async ({ approverId }) => {
    if (approverId !== APPROVER.id) throw new Error('Gateway lists another approver for this device. Compare the code again.')
    view = { ...now(), setup: { ...now().setup!, approver: { state: 'confirmed', ...APPROVER } } }
    return change({ presence: undefined, link: { state: 'ready', phones: 1, relay: true, direct: false }, controllers: [{ deviceId: PHONE, allowed: true }] })
  },
  'remote.trustGateway': async () => (view = { ...now(), setup: { ...now().setup!, followed: 'gateway' } }),
  'remote.approveDevice': async ({ code }) => {
    if (code.replace(/[\s-]/g, '').toUpperCase() !== WAITING_CODE) throw new Error('No device is waiting with that code. Check the code on the new device.')
    view = { ...now(), names: { ...now().names, dev_pixel: 'Pixel' } }
    return { view: change({ controllers: [...(now().control?.controllers ?? []), { deviceId: 'dev_pixel', allowed: true }] }), approved: 'Pixel' }
  },
  // On, the phone sent the last command of every session here.
  'remote.controlledFrom': async () => (now().control?.controllers?.length ? { deviceId: PHONE, name: 'iPhone', at: Date.now() - 2 * 60_000 } : null),
}

/** What the website answers: it has no engine on this computer. */
const nowhere = async (): Promise<never> => Promise.reject(new Error('Remote control works in the Nexus app on your computer.'))
export const remoteNowhere: Own = {
  'remote.view': async () => ({ blocked: 'engine', device: { state: 'unknown', code: null, trust: 'approvals' }, control: null, names: {} }),
  'remote.set': nowhere,
  'remote.answer': nowhere,
  'remote.sameNetwork': nowhere,
  'remote.controller': nowhere,
  'remote.dismiss': nowhere,
  'remote.requestApproval': nowhere,
  'remote.confirmApprover': nowhere,
  'remote.trustGateway': nowhere,
  'remote.approveDevice': nowhere,
  'remote.controlledFrom': async () => null,
}
