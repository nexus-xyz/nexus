import { LogOut } from 'lucide-react'
import { useAccount } from '@/models/account'
import { defineMenuItem, defineOverlay, part } from '@/models/registry'
import type { PlanSession } from '@shared/rest/planDevices'
import { failed } from '@/models/notices'

declare module '@/models/registry' {
  interface Overlays {
    'sign-out': { sessions: readonly PlanSession[]; works?: boolean }
  }
}
const leave = () => import('./leave').then((m) => m.leave(false)).catch(failed("Couldn't sign out"))
defineOverlay({ id: 'sign-out', component: part(() => import('./SignOut').then((m) => m.SignOut)) })
defineMenuItem({ id: 'person.sign-out', menu: 'person', label: 'Sign out', icon: LogOut, group: 1, when: () => useAccount.getState().auth.status === 'signed-in', run: () => void leave() })
