import { AudioLines } from 'lucide-react'
import { useEffect } from 'react'
import { useSignedIn } from '@/models/account'
import { failed } from '@/models/notices'
import { surface } from '@/models/surface'
import { cn } from '@/lib/cn'
import { IconButton } from '@/ui'
import { boxShown, useVoice } from './state'

/** Starts a voice call at a message box. The small Ask Nexus window has none: there is no room for it. */
export function Talk({ draft, session }: { draft: string; session?: string }) {
  const account = useSignedIn()
  const calls = useVoice((s) => !!s.place)
  // A hidden view takes its effects back, so this says which boxes are on screen.
  useEffect(() => boxShown(draft), [draft])
  if (!account || surface !== 'app') return null
  return <IconButton icon={AudioLines} label="Talk to Nexus" disabled={calls} className={cn('rounded-tool! text-muted-foreground', calls && 'opacity-40')} onClick={() => void import('./open').then((m) => m.open({ draft, session }), failed("Couldn't start the call"))} />
}
