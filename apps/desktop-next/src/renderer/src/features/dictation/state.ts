import { deviceStore } from '@/models/scope'

// What the button shows. Small, as it comes with the message box: what listens is in ./run.ts, and loads on first use.

export interface Note {
  words: string
  /** What the person can do about it: pick another microphone, or let the app use this one. */
  link?: 'choose' | 'allow'
}

export interface DictationState {
  /** The field it writes into, or the one whose last try was refused. */
  field?: string
  phase: 'idle' | 'starting' | 'listening' | 'refused'
  /** When it began to listen. */
  since?: number
  /** The microphone that listens. */
  microphone?: string
  note?: Note
  /** The field whose list of microphones is open. */
  menu?: string
}

export const useDictation = deviceStore<DictationState>(() => ({ phase: 'idle' }))
/** What an empty box says while it listens: its placeholder, or nothing of ours. */
export const useInvite = (field: string): 'Starting…' | 'Speak now' | undefined => useDictation((s) => (s.field !== field || !busy(s) ? undefined : s.phase === 'starting' ? 'Starting…' : 'Speak now'))
export const busy = ({ phase }: DictationState) => phase === 'starting' || phase === 'listening'
