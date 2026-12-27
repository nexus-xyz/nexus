import type { VoiceRecord, VoiceTurn } from './call'
import { clip } from './spoken'

/** What stays of a call in its session's history: the `voiceCall` event of the core protocol. */
export interface VoiceCall {
  startedAt: number
  /** "40 s", "4 min". */
  length: string
  line: string
  acted: boolean
  done: string[]
  turns: VoiceTurn[]
}

/** Undefined for a call in which nothing was said. */
export function summaryOf({ startedAt, endedAt, turns }: VoiceRecord): VoiceCall | undefined {
  if (turns.length === 0) return undefined
  const seconds = Math.max(0, Math.round((endedAt - startedAt) / 1000))
  const length = seconds < 60 ? `${seconds} s` : `${Math.round(seconds / 60)} min`
  const asked = turns.filter(({ who }) => who === 'you').map(({ text }) => `Asked: ${clip(text, 70)}`)
  return { startedAt, length, line: `${length} · ${asked.length} ${asked.length === 1 ? 'question' : 'questions'}`, acted: false, done: asked.slice(0, 3), turns }
}
