import { Share2 } from 'lucide-react'
import { useNavigation } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineMenuItem, defineOverlay, defineSlot, part } from '@/models/registry'
import { canShare } from './canShare'
import { ShareButton } from './ShareButton'

declare module '@/models/registry' {
  interface Overlays {
    'share-session': { session: string }
    /** Who outside the organization can open one share. */
    'share-outside': { id: string; title?: string }
  }
}

const share = (session: string) => openOverlay('share-session', { session })
const open = () => {
  const { route } = useNavigation.getState()
  return route.name === 'session' ? (route.params as { session: string }).session : undefined
}

defineOverlay({ id: 'share-session', component: part(() => import('./ShareSession').then((m) => m.ShareSession)) })
defineOverlay({ id: 'share-outside', component: part(() => import('./OutsideDialog').then((m) => m.OutsideDialog)) })
defineSlot({ slot: 'session.header', id: 'share', order: 5, component: ShareButton })
defineMenuItem({ id: 'session.share', menu: 'session', group: 2, order: 5, label: 'Share…', icon: Share2, movesFocus: true, when: ({ session }) => canShare(session), run: ({ session }) => share(session) })
defineCommand({ id: 'session.share', label: 'Share the session', icon: Share2, group: 'Session', when: () => canShare(open() ?? ''), run: () => share(open()!) })
