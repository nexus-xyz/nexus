// The app's sounds, played by the page or rendered to a WAV for macOS.

export type Cue = 'send' | 'answer' | 'message'

/** The tones of each: where one begins and ends in Hz, when it starts, how long it takes to fade, how loud. */
export const TONES: Record<Cue, readonly { from: number; to: number; at: number; fade: number; loud: number }[]> = {
  send: [{ from: 420, to: 640, at: 0, fade: 0.09, loud: 0.05 }],
  answer: [
    { from: 784, to: 784, at: 0, fade: 0.22, loud: 0.035 },
    { from: 1175, to: 1175, at: 0.07, fade: 0.3, loud: 0.03 },
  ],
  // A light tick, then a lower, rounder pop. The higher partials die away first,
  // leaving the soft resonance of the second hit.
  message: [
    { from: 965, to: 890, at: 0, fade: 0.14, loud: 0.063 },
    { from: 2310, to: 2120, at: 0, fade: 0.065, loud: 0.021 },
    { from: 3580, to: 3140, at: 0, fade: 0.04, loud: 0.009 },
    { from: 625, to: 552, at: 0.105, fade: 0.31, loud: 0.096 },
    { from: 1580, to: 1430, at: 0.105, fade: 0.105, loud: 0.027 },
    { from: 318, to: 296, at: 0.105, fade: 0.19, loud: 0.034 },
  ],
}
/** From nothing and back to it: a tone that starts at once clicks. */
export const [NOTHING, RISE] = [0.0001, 0.008]
