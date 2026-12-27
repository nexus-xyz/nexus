import { Suspense } from 'react'
import { useMaximized, useSessionPaneWidth } from '@/models/pane'
import { part } from '@/models/registry'
import { useSettings } from '@/models/settings'

interface Shown {
  session: string
  tool: string
  drawer?: boolean
}
// The start page and most sessions show no pane, so their first load goes without. It is fetched ahead when the app is idle.
const Later = part<Shown>(() => import('./SidePane').then((m) => m.SidePane))

/** The pane beside a session. The room of one that is still on its way is as wide as the pane, so nothing moves as it comes. */
export function SidePane(shown: Shown) {
  const usual = useSettings((s) => s.paneWidth)
  const width = useSessionPaneWidth(shown.session) ?? usual
  const fills = useMaximized(shown.session) || shown.drawer
  return (
    <Suspense fallback={<div className={fills ? 'flex-1' : 'border-l border-border'} style={fills ? undefined : { width, maxWidth: '60vw' }} />}>
      <Later {...shown} />
    </Suspense>
  )
}
