import type { Card } from './cards'
import { Splitter, spokenIn } from './sentences'
import { clip } from './spoken'

// An answer said as it streams, sentence by sentence, within a budget: once that is spent the voice stops, and at the
// turn's end it says where the rest is. What was left out is kept for "say more". A port of
// crates/nexus-desktop-voice/src/stream.rs.

/** An answer is said up to the sentence that passes this many characters. */
export const BRIEF = 280

/** What a session shows of a turn's answer now: all of it so far. */
export interface Answer {
  prose: string
  /** The prose is still being written. */
  writing: boolean
  /** What Nexus says of a card that waits, once. */
  waiting?: string
  /** The card that waits, in every read while it does. */
  card?: Card
  end?: Ending
}
/** `quiet`: what Nexus says when no prose was said. `broke`: how it stopped or failed. */
export type Ending = { quiet: string } | { broke: string }

/** What one read gives the call. */
export interface Said {
  sentences: string[]
  /** The agent works on something else: the voice ends what it says and waits. */
  paused: boolean
  waiting?: string
  card?: Card
  /** The turn ended: what the voice says last. */
  end?: string
}

const length = (text: string) => [...text].length

export class AnswerStream {
  #splitter = new Splitter()
  #seen = ''
  #said = ''
  #leftOut = false
  #rest: string[] = []

  constructor(readonly place: string) {}

  /** What the budget left out, once. */
  takeRest(): string[] {
    const rest = this.#rest
    this.#rest = []
    return rest
  }

  read(answer: Answer): Said {
    const sentences = this.#grow(answer.prose)
    // A prose shorter than what came is a stream landing: its text is back with the next read.
    const current = answer.prose === this.#seen
    if (!answer.writing && (current || answer.end)) sentences.push(...this.#say(this.#splitter.finish()))
    return { sentences, paused: !answer.writing && current && !answer.end, waiting: answer.waiting, card: answer.card, end: answer.end && this.#end(answer.end) }
  }

  /** The whole text so far. One that does not continue what came adds nothing. */
  #grow(text: string): string[] {
    if (!text.startsWith(this.#seen)) return []
    const more = text.slice(this.#seen.length)
    this.#seen = text
    return more ? this.#say(this.#splitter.push(more)) : []
  }

  #end(end: Ending): string {
    if ('broke' in end) return end.broke
    if (!this.#said) return end.quiet
    return this.#leftOut ? `The rest is in the ${this.place}.` : ''
  }

  #say(pieces: string[]): string[] {
    return pieces.flatMap((piece) => {
      const whole = spokenIn(piece, this.place)
      const said = whole && this.#fit(whole)
      if (!said) return []
      this.#said += `${this.#said && ' '}${said}`
      return said
    })
  }

  /** The sentence if there is room for it. A first one that is too long alone is cut short. */
  #fit(said: string): string | undefined {
    if (!this.#leftOut && length(this.#said) + length(said) <= BRIEF) return said
    const first = !this.#leftOut && !this.#said
    this.#leftOut = true
    if (!first) return void this.#rest.push(said)
    const cut = [...said].slice(0, BRIEF - 1).join('')
    const tail = said.slice(Math.max(cut.search(/\s\S*$/), -1) + 1).trim()
    if (tail) this.#rest.push(tail)
    return clip(said, BRIEF)
  }
}
