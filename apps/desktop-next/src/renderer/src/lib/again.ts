// "Press again to …": a warning that a second press carries out. One rule for every one of them.
//
// The press that brought the warning up, the second click of a double click and a held key never confirm it: a second
// press counts only after a moment. What is pressed also changes its name and look, so the person sees the question.

/** How long after the warning a second press does not count, in ms. Longer than a double click. */
export const AGAIN_AFTER = 600

export interface Warned {
  /** What the warning is about. A warning about something else is no warning about this. */
  what: string
  at: number
}

export const warn = (what: string, at = performance.now()): Warned => ({ what, at })

/** Whether this press carries out what was warned about. */
export const meant = (warned: Warned | undefined, what: string, at = performance.now()) => warned?.what === what && at - warned.at >= AGAIN_AFTER
