import { deviceStore, scopedStore } from '@/models/scope'
import { debouncedWriter, onOtherWindow, readJson } from '@/services/persist'
import type { VoiceState } from './call'

// What shows of a call. Small, as it comes with the message box: the call itself is in ./run.ts, and loads on first use.

/** Where a call is: the box it began at, and its session once there is one. */
export interface Place {
  draft: string
  session?: string
}

export interface Shown {
  /** Undefined: no call. */
  place?: Place
  state: VoiceState
  heard: string
  said: string
  /** Where the word that Nexus says now is in `said`. */
  word?: [from: number, to: number]
  problem?: string
  /** The system said no to the microphone. */
  refused: boolean
  muted: boolean
  micOpen: boolean
}
export const useVoice = scopedStore<Shown>(() => ({ state: 'ready', heard: '', said: '', refused: false, muted: false, micOpen: false }))

/** The boxes on screen. A call belongs to one, and lets the person know when it is out of sight. */
export const useBoxes = scopedStore<Readonly<Record<string, number>>>(() => ({}))
export function boxShown(draft: string): () => void {
  const count = (by: number) => useBoxes.setState((all) => ({ [draft]: (all[draft] ?? 0) + by }))
  count(1)
  return () => count(-1)
}

export interface VoiceSettings {
  /** Spoken progress notes. */
  notes: boolean
  /** Answer cards by voice. */
  cards: boolean
}
function read(): VoiceSettings {
  const saved = readJson<Partial<VoiceSettings> | null>('voice', null)
  return { notes: saved?.notes === true, cards: saved?.cards === true }
}
/** This device's. Both are off until the person turns them on. */
export const useVoiceSettings = deviceStore<VoiceSettings>(read)
useVoiceSettings.subscribe(debouncedWriter('voice', 0))
onOtherWindow((key) => {
  const [now, saved] = [useVoiceSettings.getState(), read()]
  if (key === 'voice' && (now.notes !== saved.notes || now.cards !== saved.cards)) useVoiceSettings.setState(saved)
})
