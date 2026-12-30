import { kept } from '@/models/kept'
import type { Palette } from '@shared/rest/colours'

export const chosenPalette = kept<Palette>('palette', { stays: true })
/** `on`: this device wears the Nexus colors after "Restore default interface", whatever the account chose, until the person chooses colors again. */
export const nexusColours = kept<true>('palette-nexus', { stays: true })

/** A theme the person chose and the account saved: this device wears it, as Settings does after a save (Colours.tsx). */
export function wearChosen(theme: Palette) {
  nexusColours.put('on', undefined)
  chosenPalette.put('current', theme)
}
