import type { SessionRow } from '@shared/nexus-kit/protocol/types'

// Whether an open question still waits. A turn can end with no event for it, and then only the row says that nothing is
// asked. But a row can also be a moment older than a new question. So a row alone hides nothing: the server is asked for
// its open questions, and only one that was here before that, and is not among them, goes.

/** A row and an event that belong together come within this, in ms. */
export const MOMENT = 1_000
/** Before the same is asked again after no answer. */
const LATER = 10_000

const saysNone = ({ state, openPrompts }: SessionRow) => openPrompts === 0 || state === 'failed' || state === 'stopped'

export class OpenQuestions {
  /** The server has them no more. */
  readonly #gone = new Set<string>()
  /** The server has them, whatever this row says. */
  readonly #there = new Set<string>()
  #row: SessionRow | undefined
  #timer: ReturnType<typeof setTimeout> | undefined
  /** An answer to a question from before counts no more. */
  #round = 0

  constructor(
    /** The questions that the server has open now. */
    private readonly ask: () => Promise<readonly string[]>,
    private readonly changed: () => void,
  ) {}

  /** Those of `prompts` that still wait. A machine that sleeps keeps its question, and its row counts it. */
  still<T extends { requestId: string }>(prompts: readonly T[], row: SessionRow | undefined): readonly T[] {
    if (!row || !saysNone(row) || prompts.length === 0) {
      this.end()
      return prompts
    }
    if (this.#row !== row) this.#there.clear()
    this.#row = row
    const open = prompts.map(({ requestId }) => requestId).filter((id) => !this.#gone.has(id) && !this.#there.has(id))
    if (open.length > 0 && this.#timer === undefined) this.#look(open, MOMENT)
    return this.#gone.size > 0 ? prompts.filter(({ requestId }) => !this.#gone.has(requestId)) : prompts
  }

  #look(open: readonly string[], wait: number) {
    const round = this.#round
    this.#timer = setTimeout(() => {
      this.ask().then(
        (has) => {
          if (round !== this.#round) return
          this.#timer = undefined
          for (const id of open) (has.includes(id) ? this.#there : this.#gone).add(id)
          this.changed()
        },
        () => round === this.#round && this.#look(open, LATER),
      )
    }, wait)
  }

  end() {
    this.#round++
    clearTimeout(this.#timer)
    this.#timer = this.#row = undefined
    this.#gone.clear()
    this.#there.clear()
  }
}
