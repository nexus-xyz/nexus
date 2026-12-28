// Two soft sounds of the app's own, made here and not files: a tap up when the person sends, a small bell when an
// answer is there. Quiet enough to be a touch and no alert.

export type Cue = 'send' | 'answer'

/** The tones of each: where one begins and ends in Hz, when it starts, how long it takes to fade, how loud. */
export const TONES: Record<Cue, readonly { from: number; to: number; at: number; fade: number; loud: number }[]> = {
  send: [{ from: 420, to: 640, at: 0, fade: 0.09, loud: 0.05 }],
  answer: [
    { from: 784, to: 784, at: 0, fade: 0.22, loud: 0.035 },
    { from: 1175, to: 1175, at: 0.07, fade: 0.3, loud: 0.03 },
  ],
}
/** From nothing and back to it: a tone that starts at once clicks. */
export const [NOTHING, RISE] = [0.0001, 0.008]
