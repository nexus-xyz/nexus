import { lazy, Suspense } from 'react'
import { usePanel } from '@/models/workbench/panel'
import { useHasMachine, useSessionRow } from '@/models/sessions'
import type { TerminalScreenProps } from './TerminalScreen'

// xterm loads with the first terminal, not with the window.
const Panel = lazy(() => import('./Panel').then((m) => ({ default: m.Panel })))
const Screen = lazy(() => import('./TerminalScreen').then((m) => ({ default: m.TerminalScreen })))

/** One terminal's screen, for another feature. */
export const TerminalScreen = (props: TerminalScreenProps) => (
  <Suspense fallback={<div className="min-h-0 flex-1 bg-well" />}>
    <Screen {...props} />
  </Suspense>
)

export interface TerminalPanelProps {
  place: string
  /** At its largest it is on top of the window, whose buttons need this much room on each side. */
  bar?: { lead: string; trail: string }
}

/** The person's terminals under the page: hidden, a part of it, or all of it. */
export function TerminalPanel(props: TerminalPanelProps) {
  const { show } = usePanel(props.place)
  const known = useSessionRow(props.place) !== undefined
  const there = useHasMachine(props.place) && known
  if (show === 'hidden' || !there) return null
  return (
    <Suspense>
      <Panel {...props} />
    </Suspense>
  )
}
