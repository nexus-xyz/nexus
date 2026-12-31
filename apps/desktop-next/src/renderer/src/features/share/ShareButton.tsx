import { Share2 } from 'lucide-react'
import { openOverlay } from '@/models/overlay'
import { usePhone } from '@/models/settings'
import { useSessionRow } from '@/models/sessions'
import { IconButton } from '@/ui'
import { canShare } from './canShare'

export function ShareButton({ session }: { session: string }) {
  // Drawn again when the row comes.
  useSessionRow(session)
  const phone = usePhone()
  // On a phone it is in the session's menu.
  return canShare(session) && !phone ? <IconButton icon={Share2} label="Share" onClick={() => openOverlay('share-session', { session })} /> : null
}
