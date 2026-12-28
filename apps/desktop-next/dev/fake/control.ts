import WebSocket from 'ws'

/** Drives one fake server of the core protocol: what it has, its clock, and what its agent does. */
export class Control {
  readonly #socket: WebSocket
  readonly #waiting: ((answer?: string) => void)[] = []
  readonly #open: Promise<void>

  constructor(url: string) {
    this.#socket = new WebSocket(url)
    this.#open = new Promise((resolve, reject) => this.#socket.once('open', resolve).once('error', reject))
    this.#socket.on('message', (answer) => this.#waiting.shift()?.(String(answer)))
  }

  /** Ends when the fake did it. */
  async do(test: object): Promise<void> {
    await this.#open
    if (this.#socket.readyState !== WebSocket.OPEN) return
    const answer = await new Promise<string | undefined>((resolve) => {
      this.#waiting.push(resolve)
      this.#socket.send(JSON.stringify({ test }))
    })
    // A world with a mistake must not look like an empty one.
    if (answer !== undefined && answer !== '{}') throw new Error(`The fake refused this: ${answer}. ${JSON.stringify(test).slice(0, 200)}`)
  }
  emit = (session: string, event: object, turn?: string) => this.do({ emit: { session, event, ...(turn && { turn }) } })
  delta = (session: string, id: string, text: string, offset?: number) => this.do({ emitDelta: { session, delta: { id, text, ...(offset !== undefined && { offset }) } } })

  close() {
    this.#socket.close()
    for (const done of this.#waiting.splice(0)) done()
  }
}
