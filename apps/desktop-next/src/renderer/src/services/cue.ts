// Two soft sounds of the app's own, made here and not files: a tap up when the person sends, a small bell when an
// answer is there. Quiet enough to be a touch and no alert.

export type Cue = 'send' | 'answer'

/** The tones of each: where one begins and ends in Hz, when it starts, how long it takes to fade, how loud. */
const TONES: Record<Cue, readonly { from: number; to: number; at: number; fade: number; loud: number }[]> = {
  send: [{ from: 420, to: 640, at: 0, fade: 0.09, loud: 0.05 }],
  answer: [
    { from: 784, to: 784, at: 0, fade: 0.22, loud: 0.035 },
    { from: 1175, to: 1175, at: 0.07, fade: 0.3, loud: 0.03 },
  ],
}

let context: AudioContext | undefined
let rests: ReturnType<typeof setTimeout> | undefined

export function playCue(cue: Cue) {
  const out = (context ??= new AudioContext())
  if (out.state === 'suspended') void out.resume()
  for (const { from, to, at, fade, loud } of TONES[cue]) {
    const start = out.currentTime + at
    const tone = out.createOscillator()
    const volume = out.createGain()
    tone.frequency.setValueAtTime(from, start)
    tone.frequency.exponentialRampToValueAtTime(to, start + fade)
    // From nothing and back to it: a tone that starts at once clicks.
    volume.gain.setValueAtTime(0.0001, start)
    volume.gain.exponentialRampToValueAtTime(loud, start + 0.008)
    volume.gain.exponentialRampToValueAtTime(0.0001, start + fade)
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
