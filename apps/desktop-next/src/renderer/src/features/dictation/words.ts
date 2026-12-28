// Where the words go: at the caret, with a space where one is needed, and never over what the person typed since. A port
// of `compose` of crates/nexus-desktop-services/src/dictation.rs, and of what the GPUI app keeps for it.

/** `words` between `before` and `after`. `caret`: right after the words. */
export function compose(before: string, words: string, after: string): { text: string; caret: number } {
  if (!words) return { text: before + after, caret: before.length }
  const head = `${before}${before && !/\s$/.test(before) ? ' ' : ''}${words}`
  return { text: `${head}${after && !/^\s/.test(after) ? ' ' : ''}${after}`, caret: head.length }
}

/** One dictation into one field: the turns that ended, then the words of the one being spoken. */
export class Dictated {
  #before: string
  #after: string
  #done = ''
  #live = ''
  /** The field's text as dictation last set it. */
  #last: string
  /** The person changed words of the turn that is spoken: what else comes of it is dropped. */
  #skips = false

  constructor(text: string, caret: number) {
    this.#before = text.slice(0, caret)
    this.#after = text.slice(caret)
    this.#last = text
  }

  #said = () => [this.#done, this.#live].filter(Boolean).join(' ')

  /**
   * Words came while the field holds `text`, with the caret at `caret`. Answers what the field holds now, or undefined
   * for no change. `stopped`: the person ended it, so words that come late land only in a text that nobody touched.
   */
  heard(words: string, ended: boolean, text: string, caret: number, stopped = false): { text: string; caret: number } | undefined {
    if (text !== this.#last) {
      if (stopped) return undefined
      this.#moved(text, caret)
    }
    if (this.#skips) {
      if (ended) this.#skips = false
      return undefined
    }
    this.#live = ended ? '' : words
    if (ended && words) this.#done = [this.#done, words].filter(Boolean).join(' ')
    const next = compose(this.#before, this.#said(), this.#after)
    if (next.text === text) return undefined
    this.#last = next.text
    return next
  }

  /** The person typed meanwhile. The words so far stay where they are, wherever that is now. */
  #moved(text: string, caret: number) {
    const said = this.#said()
    // Typing before the words moves them, typing after them does not.
    const at = said ? text.indexOf(said, Math.max(0, Math.min(this.#before.length, text.length) - 1)) : -1
    const found = at >= 0 ? at : said ? text.lastIndexOf(said) : -1
    if (found >= 0) {
      this.#before = text.slice(0, found)
      this.#after = text.slice(found + said.length)
    } else {
      this.#skips = !!this.#live
      this.#done = this.#live = ''
      this.#before = text.slice(0, caret)
      this.#after = text.slice(caret)
    }
    this.#last = text
  }
}
