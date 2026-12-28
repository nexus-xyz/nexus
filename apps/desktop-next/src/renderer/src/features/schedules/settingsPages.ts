import { defineSettingsSection, part } from '@/models/registry'
import { useSchedules } from '@/models/schedules'

defineSettingsSection({
  id: 'schedules',
  label: 'Schedules',
  row: 'schedules',
  // Until the engine said, a link to it waits there.
  visible: () => useSchedules.getState().on !== false,
  useSign: () => {
    const waiting = useSchedules((s) => s.list.filter((one) => one.waitsForPerson && !one.enabled).length)
    return waiting ? `${waiting} waiting` : undefined
  },
  words: 'schedule scheduled sessions automation cron timer repeat every day weekly webhook run later',
  finds: () => useSchedules.getState().list.map(({ id, title }) => ({ anchor: id, label: title, words: 'schedule', minor: true })),
  component: part(() => import('./Schedules').then((m) => m.Schedules)),
})
