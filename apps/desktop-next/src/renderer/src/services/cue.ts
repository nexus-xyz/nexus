import { type Cue, NOTHING, RISE, TONES } from '@shared/cue'

let context: AudioContext | undefined
let rests: ReturnType<typeof setTimeout> | undefined

/** Plays it in the page. Not on a Mac: src/main/cue.ts says why. */
export function playCue(cue: Cue) {
  const out = (context ??= new AudioContext())
  if (out.state === 'suspended') void out.resume()
  for (const { from, to, at, fade, loud } of TONES[cue]) {
    const start = out.currentTime + at
    const tone = out.createOscillator()
    const volume = out.createGain()
    tone.frequency.setValueAtTime(from, start)
    tone.frequency.exponentialRampToValueAtTime(to, start + fade)
    volume.gain.setValueAtTime(NOTHING, start)
    volume.gain.exponentialRampToValueAtTime(loud, start + RISE)
    volume.gain.exponentialRampToValueAtTime(NOTHING, start + fade)
    tone.connect(volume).connect(out.destination)
    tone.start(start)
    tone.stop(start + fade)
  }
  // Open, it keeps the computer's sound output awake.
  clearTimeout(rests)
  rests = setTimeout(() => {
    void out.close()
    context = undefined
  }, 2_000)
}
