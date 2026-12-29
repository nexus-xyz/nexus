import type { RemoteApi, RemoteView } from '@shared/contract'

// Remote control on the fake.
// Off, as on a new computer. `?remote=phone` has a phone that asks to turn it on, `?remote=pending` is a computer that
// waits for an approval, `?remote=on` is on with a phone, and
// `?remote=older` was turned on before servers kept sessions.

type Own = { [M in keyof RemoteApi]: (params: RemoteApi[M]['params']) => Promise<RemoteApi[M]['result']> }

const PHONE = 'dev_iphone'

function start(): RemoteView {
  const wanted = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('remote')
  const on = wanted === 'on' || wanted === 'older'
  return {
    device: { state: wanted === 'pending' ? 'pending' : 'trusted', code: 'S6324WBKGOCM3TNW', trust: 'approvals' },
    control: wanted === 'pending' ? { available: false, enabled: false, reason: 'Approve this computer on one of your trusted devices first.' } : {
      available: true,
      enabled: on,
      endToEnd: false,
      ...(wanted === 'phone' && { turnOnAsks: [{ deviceId: PHONE, name: 'iPhone', askedAt: Date.now() }] }),
      ...(on && { consent: wanted === 'on' ? true : undefined, link: { state: 'ready', phones: 1, relay: true, direct: false }, controllers: [{ deviceId: PHONE, allowed: true, lastUsed: Date.now() - 4 * 60_000 }] }),
    },
    freshSignIn: true,
    names: { [PHONE]: 'iPhone' },
  }
}

let view: RemoteView | undefined
const now = () => (view ??= start())
const change = (control: Partial<NonNullable<RemoteView['control']>>) => (view = { ...now(), control: { ...now().control!, ...control } })

export const remoteSample: Own = {
  'remote.view': async () => now(),
  'remote.set': async ({ enabled }) => change({ enabled, link: enabled ? { state: 'ready', phones: 0, relay: true, direct: false } : { state: 'off' } }),
  'remote.answer': async ({ accept }) => change({ consent: accept, enabled: accept, ...(accept && { turnOnAsks: [], link: { state: 'ready', phones: 0, relay: true, direct: false } }) }),
  'remote.sameNetwork': async ({ on }) => change({ sameNetwork: on }),
  'remote.controller': async ({ deviceId, answer }) => {
    const asks = (now().control?.asks ?? []).filter((ask) => ask.deviceId !== deviceId)
    const others = (now().control?.controllers ?? []).filter((one) => one.deviceId !== deviceId)
    return change({ asks, controllers: answer === 'decline' ? others : [...others, { deviceId, allowed: answer === 'allow' }] })
  },
  'remote.dismiss': async ({ deviceId }) => change({ turnOnAsks: (now().control?.turnOnAsks ?? []).filter((ask) => ask.deviceId !== deviceId) }),
  'remote.requestApproval': async () => (view = { ...now(), device: { ...now().device, state: 'pending' } }),
  // On, the phone sent the last command of every session here.
  'remote.controlledFrom': async () => (now().control?.controllers?.length ? { deviceId: PHONE, name: 'iPhone', at: Date.now() - 2 * 60_000 } : null),
}

/** What the website answers: it has no engine on this computer. */
const nowhere = async (): Promise<never> => Promise.reject(new Error('Remote control works in the Nexus app on your computer.'))
export const remoteNowhere: Own = {
  'remote.view': async () => ({ blocked: 'engine', device: { state: 'unknown', code: null, trust: 'approvals' }, control: null, freshSignIn: false, names: {} }),
  'remote.set': nowhere,
  'remote.answer': nowhere,
  'remote.sameNetwork': nowhere,
  'remote.controller': nowhere,
  'remote.dismiss': nowhere,
  'remote.requestApproval': nowhere,
  'remote.controlledFrom': async () => null,
}
