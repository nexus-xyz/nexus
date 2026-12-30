import { scopedStore } from '@/models/scope'

/** The agent's interface change that the window shows as a preview, and when it goes back by itself (`Date.now()`).
 *  Here alone, so that the app can tell whether to draw the card without loading what checks a change (./preview.ts). */
export interface Shown {
  id: string
  why: string
  until: number
}

export const useShown = scopedStore<{ shown: Shown | null }>(() => ({ shown: null }))
