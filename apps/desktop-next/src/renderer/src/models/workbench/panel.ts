import { useSyncExternalStore } from 'react'
import { bySession, kept } from '../kept'
import { showsElsewhere } from '../pane'
import { scopedStore } from '../scope'
import { knownSession, useSessionRow } from '../sessions/lists'
import { isProjectPlace } from './place'

// The terminal panel under the page. Whether it is there belongs to the session: a new one starts without it. How tall it
// is belongs to the project.

export interface PanelLayout {
  show: 'hidden' | 'shown' | 'maximized'
  /** Absent: a third of the room. */
  height?: number
}

export const HIDDEN: PanelLayout = { show: 'hidden' }
const LEAST = 120

/** Closes it, or opens it at the height it had. */
export const toggled = ({ show, height }: PanelLayout): PanelLayout => ({ show: show === 'hidden' ? 'shown' : 'hidden', height })
export const maximizeToggled = ({ show, height }: PanelLayout): PanelLayout => ({ show: show === 'maximized' ? 'shown' : 'maximized', height })
/** How tall it is in `room`: at least 120 px, which it also leaves to the page. */
export function heightIn(room: number, wanted?: number): number {
  const least = Math.min(LEAST, room)
  return Math.round(Math.min(Math.max(wanted ?? room / 3, least), Math.max(room - LEAST, least)))
}

const heights = kept<{ height?: number }>('terminal-panel')
const shows = kept<'shown' | 'maximized'>('terminal-shown', { session: bySession })
/** Sessions whose panel the person opened in this window. Only for those does it start a shell by itself: going through
 *  the sessions of a project must not start one in each, nor wake a computer in the cloud. */
const useAsked = scopedStore<Record<string, number | undefined>>(() => ({}))
/** A press this old is not why it is on screen. */
const FRESH = 5_000

const NONE = 'none'
const keyOf = (place: string) => knownSession(place)?.row.project ?? NONE
const layoutOf = (show: PanelLayout['show'] = 'hidden', height?: number): PanelLayout => (show === 'hidden' && height === undefined ? HIDDEN : { show, height })

// Terminals start with the first session: its project alone has none.
export const panelOf = (place: string): PanelLayout => (isProjectPlace(place) ? HIDDEN : layoutOf(shows.getState()[place], heights.getState()[keyOf(place)]?.height))
export function usePanel(place: string | undefined): PanelLayout {
  const project = useSessionRow(place)?.project
  const none = place === undefined || isProjectPlace(place)
  const show = shows((all) => (none ? undefined : all[place]))
  const height = heights((all) => (none ? undefined : all[project ?? NONE]?.height))
  return layoutOf(show, height)
}
export const panelAsked = (place: string) => performance.now() - (useAsked.getState()[place] ?? -Infinity) < FRESH

function put(place: string, layout: PanelLayout) {
  shows.put(place, layout.show === 'hidden' ? undefined : layout.show)
  if (layout.height !== panelOf(place).height) heights.put(keyOf(place), layout.height === undefined ? undefined : { height: layout.height })
}
const asks = (place: string) => useAsked.setState({ [place]: performance.now() })

export function showPanel(place: string) {
  asks(place)
  if (panelOf(place).show === 'hidden') put(place, toggled(panelOf(place)))
}
export function hidePanel(place: string) {
  useAsked.setState({ [place]: undefined })
  if (panelOf(place).show !== 'hidden') put(place, toggled(panelOf(place)))
}
export function togglePanel(place: string) {
  if (panelOf(place).show === 'hidden') showPanel(place)
  else hidePanel(place)
}
export function maximizePanel(place: string) {
  asks(place)
  put(place, maximizeToggled(panelOf(place)))
}

let waiting: ReturnType<typeof setTimeout> | undefined
let pending: { place: string; height: number } | undefined
const live = scopedStore<{ height?: number }>(() => ({}))
/** The height under the pointer. The device keeps it once the drag rests. */
export const usePanelDrag = () => live((s) => s.height)
export function resizePanel(place: string, height: number) {
  live.setState({ height })
  pending = { place, height }
  clearTimeout(waiting)
  waiting = setTimeout(settlePanel, 400)
}
export function settlePanel() {
  clearTimeout(waiting)
  if (!pending) return
  const { place, height } = pending
  pending = undefined
  if (panelOf(place).show !== 'hidden') put(place, { show: 'shown', height })
  live.setState({ height: undefined })
}
/** Back to a third of the room. `whole`: hidden too, as it was at first. */
export function resetPanel(place: string, whole = false) {
  pending = undefined
  live.setState({ height: undefined })
  put(place, whole ? HIDDEN : { show: panelOf(place).show })
}

const watchWindow = (changed: () => void) => (window.addEventListener('resize', changed), () => window.removeEventListener('resize', changed))
export const useWindowHeight = () => useSyncExternalStore(watchWindow, () => window.innerHeight)
export const useWindowWidth = () => useSyncExternalStore(watchWindow, () => window.innerWidth)

// The person's shells are in the panel and no longer a tool of the pane.
showsElsewhere('terminal', (place) => (showPanel(place), true))
