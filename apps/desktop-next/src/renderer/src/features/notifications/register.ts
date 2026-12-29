import { BellOff } from 'lucide-react'
import { setPrefs, useDesktop } from '@/models/desktop'
import { defineMenuItem } from '@/models/registry'

const muted = () => useDesktop.getState().state?.prefs.notify.muted ?? []
defineMenuItem({
  id: 'session.mute',
  reads: true,
  menu: 'session',
  group: 4,
  order: 60,
  // A hidden Mute would leave a session muted with no way back.
  fixed: true,
  icon: BellOff,
  label: ({ session }) => (muted().includes(session) ? 'Unmute' : 'Mute'),
  when: () => useDesktop.getState().state !== null,
  run: ({ session }) => void setPrefs({ notify: { muted: muted().includes(session) ? muted().filter((id) => id !== session) : [session, ...muted()] } }),
})
