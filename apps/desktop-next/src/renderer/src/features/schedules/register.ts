import { CalendarClock, CalendarPlus } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { defineCommand, defineMenuItem, defineOverlay, part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { useSchedules } from '@/models/schedules'

declare module '@/models/registry' {
  interface Overlays {
    /** The one to change. A new one is made by talking (features/home, NewSchedule). */
    schedule: { schedule: string }
  }
}
const on = () => useSchedules.getState().on === true
const here = (project: string) => useLists.getState().projects.find(({ id }) => id === project)?.server === 'local'
defineOverlay({ id: 'schedule', component: part(() => import('./Form').then((m) => m.ScheduleForm)) })
defineCommand({ id: 'schedule.new', label: 'New schedule', icon: CalendarPlus, group: 'Projects', when: () => on() && useLists.getState().projects.some(({ server }) => server === 'local'), run: () => navigate('new-schedule', {}) })
defineMenuItem({ id: 'project.schedule', menu: 'project', group: 4, order: 7, label: 'New schedule', icon: CalendarClock, movesFocus: true, when: ({ project }) => on() && here(project), run: ({ project }) => navigate('new-schedule', { project }) })
