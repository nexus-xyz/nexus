import type { Overlays } from './registry'
import { scopedStore } from './scope'

// At most one overlay (a dialog, a sheet, the palette) is open in a window. Opening one closes the other. Menus and
// popovers under a button take care of themselves.

interface Open {
  id: keyof Overlays
  props: object
}

export const useOverlay = scopedStore<{ open: Open | null }>(() => ({ open: null }), { early: true })

type Args<Id extends keyof Overlays> = Record<never, never> extends Overlays[Id] ? [props?: Overlays[Id]] : [props: Overlays[Id]]

/** `openOverlay('rename-session', { session })`. */
export const openOverlay = <Id extends keyof Overlays>(id: Id, ...[props]: Args<Id>) => useOverlay.setState({ open: { id, props: props ?? {} } })
export const closeOverlay = () => useOverlay.setState({ open: null })
export const toggleOverlay = <Id extends keyof Overlays>(id: Id, ...args: Args<Id>) =>
  useOverlay.getState().open?.id === id ? closeOverlay() : openOverlay(id, ...args)
