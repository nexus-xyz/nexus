import { CirclePause, Moon } from 'lucide-react'
import { defineMenuItem, defineSlot, part } from '@/models/registry'
import { useLeaving } from '@/models/sessions'
import { useEarlyStops } from '@/models/sessions/earlyStop'
import { machineNow } from './machines'
import { MachineLine } from './MachineLine'

// ---- A cloud session's menu, "Keep awake". Only a server that pushes the machines takes a hold (`hold` is then known).

const AWAKE = { label: 'Keep awake', icon: Moon }
const awake = (session: string) => {
  const machine = machineNow(session)
  return machine?.state === 'ready' && machine.hold !== undefined ? machine : undefined
}
const choice = (id: string, order: number, label: string, hold: { minutes?: number } | null, checked: (hold: { until?: number } | null) => boolean) =>
  defineMenuItem({
    id: `session.awake.${id}`,
    menu: 'session',
    group: 3,
    order,
    under: AWAKE,
    label,
    when: ({ session }) => !!awake(session),
    checked: ({ session }) => checked(awake(session)?.hold ?? null),
    run: ({ session }) => {
      const machine = awake(session)
      if (machine) void import('./actions').then((m) => m.keepAwake(machine.id, hold))
    },
  })
choice('settings', 50, 'Use my settings', null, (hold) => !hold)
// A time runs out by itself, so none of these stays marked: the menu cannot say which one was picked.
choice('1h', 51, 'For 1 hour', { minutes: 60 }, () => false)
choice('4h', 52, 'For 4 hours', { minutes: 240 }, () => false)
choice('archived', 53, 'Until I archive the session', {}, (hold) => !!hold && hold.until === undefined)
defineMenuItem({
  id: 'session.sleep',
  menu: 'session',
  group: 3,
  order: 54,
  label: 'Put the machine to sleep',
  icon: CirclePause,
  when: ({ session }) => !!awake(session),
  run: ({ session }) => {
    const machine = awake(session)
    if (machine) void import('./actions').then((m) => m.putToSleep(machine.id))
  },
})
// A start on its way out, also one from before the app was closed: its words come back when it is gone.
const watchLeaving = (all: ReturnType<typeof useLeaving.getState>) => Object.keys(all).length > 0 && void import('./leave').then((m) => m.watchLeaving(), () => undefined)
useLeaving.subscribe(watchLeaving)
// A start that was stopped before its answer, when the app quit in the middle.
const watchEarly = (all: ReturnType<typeof useEarlyStops.getState>) => Object.keys(all).length > 0 && void import('./early').then((m) => m.lookEarly(), () => undefined)
useEarlyStops.subscribe(watchEarly)
watchEarly(useEarlyStops.getState())
watchLeaving(useLeaving.getState())
defineSlot({ slot: 'session.tray', id: 'cloud.machine', order: 95, component: MachineLine })
defineSlot({ slot: 'session.header', id: 'cloud.panel', order: 0.5, fixed: true, component: part(() => import('./CloudButton').then((m) => m.CloudButton), 'first') })
