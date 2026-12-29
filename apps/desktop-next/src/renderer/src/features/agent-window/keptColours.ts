import { kept } from '@/models/kept'
import type { Colours } from './preview'

/** An agent's change the person kept, over the one kept before it, and the person's own colours it was kept over
 *  (their catalog form, as JSON): when those change, what an agent changed gives way. */
export interface KeptColours {
  id: string
  change: Colours
  before: KeptColours | null
  over: string
}

/** Like the chosen colour theme (features/appearance/chosenPalette.ts): every window of the person wears it, and a
 *  change in one window shows in the others at once. Small, so that each window can tell at startup whether to load
 *  what paints it (./register.ts). */
export const keptColours = kept<KeptColours>('agent-colours', { stays: true })
