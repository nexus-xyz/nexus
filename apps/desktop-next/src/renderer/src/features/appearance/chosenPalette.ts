import { kept } from '@/models/kept'
import type { Palette } from '@shared/rest/colours'

export const chosenPalette = kept<Palette>('palette', { stays: true })
/** `on`: this device wears the Nexus colors after "Restore default interface", whatever the account chose, until the person chooses colors again. */
export const nexusColours = kept<true>('palette-nexus', { stays: true })

/**
 * The background the person gave one of their own themes, by the theme's id, while the account doesn't keep it (a
 * Gateway that doesn't know `background` in account themes yet): this device keeps it and wears it with the theme.
 */
export const ownBackgrounds = kept<unknown>('theme-backgrounds', { stays: true })

/** `theme` with the background this device keeps for it, when the account keeps none. */
export function withOwnBackground(id: string, theme: Palette): Palette {
  const own = ownBackgrounds.getState()[id]
  return own === undefined || theme.background !== undefined ? theme : { ...theme, background: own }
}

/** A theme the person chose and the account saved: this device wears it, as Settings does after a save (Colours.tsx). */
export function wearChosen(theme: Palette) {
  nexusColours.put('on', undefined)
  chosenPalette.put('current', theme)
}
