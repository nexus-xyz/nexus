// The shape of the token that `claude setup-token` prints, and the one way it is held (src/host/plans/README.md).

const PREFIX = 'sk-ant-oat'
const SHAPE = /sk-ant-oat\d\d-[A-Za-z0-9_-]{20,}/
const WHOLE = new RegExp(`^${SHAPE.source}$`)

/**
 * A token that does not show itself: not in a log, not as JSON, not in an error, not when it is sent to a window.
 * Each place that calls `reveal` is in src/host/plans/README.md, and its test counts them.
 */
export class PlanToken {
  readonly #value: string
  private constructor(value: string) {
    this.#value = value
  }
  /** Undefined: that is no setup token. */
  static of(text: string): PlanToken | undefined {
    const value = text.trim()
    return WHOLE.test(value) ? new PlanToken(value) : undefined
  }
  reveal(): string {
    return this.#value
  }
  same(other: PlanToken | undefined): boolean {
    return !!other && other.#value === this.#value
  }
  toString() {
    return '[plan token]'
  }
  toJSON() {
    return '[plan token]'
  }
  [Symbol.for('nodejs.util.inspect.custom')]() {
    return '[plan token]'
  }
}

/** The token in what a terminal showed. Escapes are spaces by then, so no word is glued to it. */
export const tokenIn = (text: string): PlanToken | undefined => {
  const found = SHAPE.exec(text)?.[0]
  return found ? PlanToken.of(found) : undefined
}

/** Any text without a token, also a cut one: the last net under logs and errors. */
export const withoutTokens = (text: string) => (text.includes(PREFIX) ? text.replace(/sk-ant-oat[A-Za-z0-9_-]*/g, '[plan token]') : text)
