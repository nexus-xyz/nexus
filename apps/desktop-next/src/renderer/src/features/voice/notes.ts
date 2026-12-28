import { aside } from './asides'
import type { Reading } from './progress'

// What a call says besides the agent's answers: the rest of a brief on "say more", the step on "status", and, when the
// person turned them on, short progress notes. A port of crates/nexus-desktop-voice/src/notes.rs.

/** A note waits this long after Nexus last spoke, and after the turn was asked. */
export const NOTE_GAP = 20_000
export const IDLE = "The agent isn't working on anything now."

export class Notes {
  /** Spoken progress notes are on. */
  auto = false
  #rest: string[] = []
  #reading: Reading | undefined
  #pending: string | undefined
  #quietSince = 0
  #talking = false

  /** An answer's brief ended: `rest` is what it left out. */
  briefEnded(rest: string[]) {
    this.#rest = rest
  }

  /** The person asked a turn. What the call says itself, or undefined: it goes to the agent. Each turn ends the offer of the rest. */
  asked(words: string, now: number): string[] | undefined {
    const rest = this.#rest
    this.#rest = []
    this.#pending = undefined
    this.#quietSince = now
    const asks = aside(words)
    if (asks === 'more' && rest.length) return rest
    return asks === 'status' && this.#reading ? [this.#status()] : undefined
  }

  /** "Read the rest", said right after the closing line, which has the same words: it is the person's, not the echo. */
  offersMore = (words: string) => this.#rest.length > 0 && aside(words) === 'more'

  /** Words heard while the agent works on the call's turn: the step, when they ask for it. An aside never steers the agent. */
  duringWork = (words: string) => (aside(words) && this.#reading ? this.#status() : undefined)

  /** Words heard while a card waits: an aside is never its answer. Undefined for words that are not one. */
  besideCard(words: string): string[] | undefined {
    const asks = aside(words)
    if (!asks) return undefined
    if (asks === 'more' && this.#rest.length) {
      const rest = this.#rest
      this.#rest = []
      return rest
    }
    return this.#reading ? [this.#status()] : []
  }

  #status = () => this.#reading?.now ?? IDLE

  read(reading: Reading) {
    if (this.auto && reading.milestone) this.#pending = reading.milestone
    this.#reading = reading
  }

  heard(talking: boolean) {
    this.#talking = talking
  }
  /** Nexus spoke. */
  voiced(now: number) {
    this.#quietSince = Math.max(this.#quietSince, now)
  }

  /** The note to say now, once: the call thinks on its turn, the person is quiet, and nothing was said for a while. */
  due(thinking: boolean, now: number): string | undefined {
    if (!this.auto || !thinking || this.#talking || now - this.#quietSince < NOTE_GAP || !this.#pending) return undefined
    const note = this.#pending
    this.#pending = undefined
    this.#quietSince = now
    return note
  }
}
