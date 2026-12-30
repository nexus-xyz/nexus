import { onLink } from '@/models/desktop'
import { failed } from '@/models/notices'
import { defineOverlay, defineSlot, part } from '@/models/registry'
import { LinkNotesSlot } from './LinkNotesSlot'

declare module '@/models/registry' {
  interface Overlays {
    install: { handle: string; item: string; referrer: string | null }
  }
}
defineOverlay({ id: 'install', component: part(() => import('./Install').then((m) => m.Install)) })
defineSlot({ id: 'links.notes', slot: 'home.below', order: 1, fixed: true, component: LinkNotesSlot })
// Only a link loads what opens one.
onLink((link) => void import('./open').then((m) => m.openLink(link), failed("Couldn't open the link")))
