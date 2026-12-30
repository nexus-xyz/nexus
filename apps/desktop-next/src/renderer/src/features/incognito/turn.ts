import { setIncognito, useIncognito } from '@/models/incognito'
import { scopedStore } from '@/models/scope'

/** What New session offers now (./offer.ts): the shortcut works only where the button is. */
export const useOffered = scopedStore<{ shown: boolean; must: boolean }>(() => ({ shown: false, must: false }))

export const SHORTCUT = 'Mod+Shift+P'

/** Turns incognito over. From a button the page fills from its centre; from the keyboard it fades. */
export function toggleIncognito(from?: Element | null) {
  const { shown, must } = useOffered.getState()
  if (!shown || must) return
  const on = !useIncognito.getState().on
  if (!from) return setIncognito(on, { turn: 'fade' })
  const at = from.getBoundingClientRect()
  setIncognito(on, { turn: 'wipe', origin: { x: at.left + at.width / 2, y: at.top + at.height / 2 } })
}
