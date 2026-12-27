import { CalendarClock, CalendarPlus } from 'lucide-react'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineMenuItem, defineOverlay, part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { useSchedules } from '@/models/schedules'

declare module '@/models/registry' {
  interface Overlays {
    /** `schedule`: the one to change. Without it, a new one. */
    schedule: { schedule?: string; project?: string }
  }
}
const on = () => useSchedules.getState().on === true
const here = (project: string) => useLists.getState().projects.find(({ id }) => id === project)?.server === 'local'
defineOverlay({ id: 'schedule', component: part(() => import('./Form').then((m) => m.ScheduleForm)) })
defineCommand({ id: 'schedule.new', label: 'New schedule…', icon: CalendarPlus, group: 'Projects', when: () => on() && useLists.getState().projects.some(({ server }) => server === 'local'), run: () => openOverlay('schedule', {}) })
defineMenuItem({ id: 'project.schedule', menu: 'project', group: 4, order: 7, label: 'New schedule…', icon: CalendarClock, movesFocus: true, when: ({ project }) => on() && here(project), run: ({ project }) => openOverlay('schedule', { project }) })
