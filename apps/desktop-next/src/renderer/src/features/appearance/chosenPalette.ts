import { kept } from '@/models/kept'
import type { Palette } from '@shared/rest/colours'

export const chosenPalette = kept<Palette>('palette', { stays: true })
/** `on`: this device wears the Nexus colors after "Restore default interface", whatever the account chose, until the person chooses colors again. */
export const nexusColours = kept<true>('palette-nexus', { stays: true })
