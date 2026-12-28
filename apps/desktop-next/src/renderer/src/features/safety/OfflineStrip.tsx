import { Hourglass, WifiOff } from 'lucide-react'
import { useLists } from '@/models/sessions'
import { platform } from '@/services/platform'
import { Icon } from '@/ui'
import { useOutage } from './state'
import { offlineWords } from './words'

/** The network is away, or Nexus holds this page back. A session gives it a room of its own over the transcript; over any other view it floats. */
export function OfflineStrip({ session }: { session?: string }) {
  const outage = useOutage()
  const row = useLists((s) => (session ? s.sessions.get(session)?.row : undefined))
  if (!outage) return null
  const words = (
    <>
      <Icon icon={outage === 'tab' || outage === 'some' ? Hourglass : WifiOff} className="shrink-0 text-icon" />
      <span>{offlineWords(row?.where ?? (platform().has.localEngine ? undefined : { kind: 'cloud' }), outage)}</span>
    </>
  )
  // The transcript keeps what the person reads where it is when this comes and goes (session/Transcript).
  if (session)
    return (
      <div role="status" className="animate-fade flex shrink-0 items-center gap-3 border-b border-border px-4 py-2 text-sm text-muted-foreground">
        {words}
      </div>
    )
  return (
    // It floats just under the view's bar: it takes no room, so nothing jumps when the network goes and comes.
    <div className="relative z-10 h-0 shrink-0">
      <div role="status" className="animate-fade absolute inset-x-4 top-14 flex items-center gap-3 rounded-md border border-border bg-lid px-3 py-1.5 text-sm text-muted-foreground shadow-pop">{words}</div>
    </div>
  )
}
