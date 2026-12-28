// What a voice call plays: pieces of speech, one right after the other, and the system's own voice for when there are
// none. The browser engine knows what it plays itself, so the microphone's echo cancellation takes it out again.

/** One piece of speech, ready to play. */
export interface Sound {
  /** Starts `after` seconds from now. False: it cannot. */
  start(after: number): boolean
  /** It plays, or waits to start. */
  playing(): boolean
  stop(): void
  /** Its length, and how far it is, in seconds. */
  readonly duration: number
  position(): number
  /** How loud it is now, 0 to 1. */
  loudness(): number
}

let context: AudioContext | undefined
/** Closed, the computer's sound output rests. */
export function closeSound() {
  void context?.close()
  context = undefined
}

/** The loudness of speech, which is around -20 dB, on a scale of 0 to 1. */
export const meter = (power: number) => (power > 0 ? Math.min(1, Math.max(0, (20 * Math.log10(power) + 50) / 50)) : 0)

/** An MP3 in base64, as a sound. It rejects what cannot be played. */
export async function loadSound(base64: string): Promise<Sound> {
  const at = (context ??= new AudioContext())
  const bytes = Uint8Array.from(atob(base64), (char) => char.charCodeAt(0))
  const buffer = await at.decodeAudioData(bytes.buffer)
  const source = at.createBufferSource()
  const analyser = at.createAnalyser()
  analyser.fftSize = 1024
  source.buffer = buffer
  source.connect(analyser).connect(at.destination)
  let state: 'waits' | 'plays' | 'over' = 'waits'
  let since = 0
  source.onended = () => (state = 'over')
  const samples = new Float32Array(analyser.fftSize)
  return {
    duration: buffer.duration,
    start(after) {
      if (at.state === 'closed') return false
      if (at.state === 'suspended') void at.resume()
      since = at.currentTime + after
      source.start(since)
      state = 'plays'
      return true
    },
    playing: () => state === 'plays',
    stop() {
      if (state === 'plays') source.stop()
      state = 'over'
      analyser.disconnect()
    },
    position: () => (state === 'plays' ? Math.min(Math.max(at.currentTime - since, 0), buffer.duration) : state === 'over' ? buffer.duration : 0),
    loudness() {
      if (state !== 'plays') return 0
      analyser.getFloatTimeDomainData(samples)
      return meter(Math.sqrt(samples.reduce((sum, one) => sum + one * one, 0) / samples.length))
    },
  }
}

/** The system's own voice, for one text at a time. */
export interface SystemVoice {
  /** False: this computer has no voice. */
  speak(text: string): boolean
  speaking(): boolean
  /** The character it says now. Undefined: it does not tell. */
  at(): number | undefined
  stop(): void
}

export function systemVoice(): SystemVoice {
  const synth = typeof speechSynthesis === 'undefined' ? undefined : speechSynthesis
  // The list fills in a moment after it is first asked for.
  synth?.getVoices()
  let saying: SpeechSynthesisUtterance | undefined
  let char: number | undefined
  return {
    speak(text) {
      if (!synth?.getVoices().length) return false
      const utterance = new SpeechSynthesisUtterance(text)
      const over = () => {
        if (saying === utterance) saying = undefined
      }
      utterance.onend = over
      utterance.onerror = over
      utterance.onboundary = ({ charIndex }) => {
        if (saying === utterance) char = charIndex
      }
      char = undefined
      saying = utterance
      synth.speak(utterance)
      return true
    },
    speaking: () => saying !== undefined,
    at: () => char,
    stop() {
      saying = undefined
      synth?.cancel()
    },
  }
}
