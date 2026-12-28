import { kept } from '@/models/kept'
import type { Palette } from '@shared/rest/colours'

export const chosenPalette = kept<Palette>('palette', { stays: true })
