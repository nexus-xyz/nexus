import { defineRest } from './api'

// Nexus's voice, one sentence at a time. (Speech to text goes another way: src/shared/speech.ts.)

/** The most characters of one piece: Gateway's limit. */
export const SPEECH_MAX = 500

export interface Speech {
  /** An MP3, in base64. */
  audio: string
  /** When each word is said, in seconds, if the service tells. */
  words: { text: string; start: number; end: number }[]
}

declare module './api' {
  interface RestApi {
    /** `previous` and `next`: the sentences around it, so the voice keeps one tone. */
    'voice.say': { params: { text: string; previous?: string; next?: string }; result: Speech }
  }
}

export default defineRest<'voice'>({
  'voice.say': async ({ text, previous, next }, rest) => {
    const answer = await rest.post<Partial<Speech> | null>('/v1/chat/voice-speech', { text, timestamps: true, previous_text: previous, next_text: next }, { accept: 'application/json, audio/mpeg' })
    if (typeof answer?.audio !== 'string' || !answer.audio) throw new Error("Couldn't play the voice.")
    const words = (Array.isArray(answer.words) ? answer.words : []).filter((one) => Number.isFinite(one?.start))
    return { audio: answer.audio, words }
  },
})
