import { Share2 } from 'lucide-react'
import { openOverlay } from '@/models/overlay'
import { useSessionRow } from '@/models/sessions'
import { IconButton } from '@/ui'
import { canShare } from './canShare'

export function ShareButton({ session }: { session: string }) {
  // Drawn again when the row comes.
  useSessionRow(session)
  return canShare(session) ? <IconButton icon={Share2} label="Share" onClick={() => openOverlay('share-session', { session })} /> : null
}
