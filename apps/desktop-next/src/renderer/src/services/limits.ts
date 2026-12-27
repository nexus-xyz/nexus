import { CallError, Client, type Config, type Transport } from '@shared/nexus-kit/protocol/client'

// The server's limits on calls, subscriptions and connections (`rate_limited`, `subscription_limit`). They count for all
// tabs of a person together, so one tab cannot know them ahead. Reaching one is no error: the page waits as long as the
// server says and goes on by itself. The kit's client does so for connections and subscriptions, and not for calls.

/** How long a call waits before whoever asked hears of it. The server's minute starts anew in a minute at most. */
const LONGEST = 3 * 60_000
const FIRST = 1_000
const GROWN = 30_000
/** A subscription tries again within 30 s, or later when the server says so. Nobody waits for one that did not. */
const FORGOTTEN = 45_000

type Fields = Record<string, unknown>
interface Waiting {
  /** The order in which they were asked. */
  at: number
  call: string
  args: Fields | undefined
  since: number
  resolve(answer: Fields): void
  reject(error: unknown): void
  /** The server's last refusal. */
  refused?: unknown
}

/** Only this code. Others of its type are about one thing, such as a session's terminals, and waiting does not help there. */
const isLimited = (error: unknown): error is CallError => error instanceof CallError && error.code === 'rate_limited'

/** A client whose calls wait in one line while the server takes no more. They go in the order the page asked, so a Stop
 *  stays behind the message before it. A refused call was not done, so it goes again as it was. */
export class PatientClient extends Client {
  #asked = 0
  #line: Waiting[] = []
  #timer: ReturnType<typeof setTimeout> | undefined
  #until = 0
  #wait = FIRST
  /** The line moves. */
  #moving = false

  constructor(
    config: Config,
    transport: Transport,
    private readonly tell: (waits: boolean) => void = () => {},
  ) {
    super(config, transport)
  }

  override request(call: string, args?: Fields): Promise<Fields> {
    return new Promise((resolve, reject) => {
      const one: Waiting = { at: this.#asked++, call, args, since: Date.now(), resolve, reject }
      if (this.#timer || this.#moving) this.#line.push(one)
      else void this.#go(one)
    })
  }

  /** Somebody else is here now: what waits is not theirs. */
  forget(): void {
    clearTimeout(this.#timer)
    this.#timer = undefined
    this.#wait = FIRST
    for (const one of this.#line.splice(0)) one.reject(one.refused ?? new CallError('notConnected', 'Not connected.'))
    this.tell(false)
  }

  /** Whether the server took it, or refused it for good. */
  #go(one: Waiting): Promise<boolean> {
    return super.request(one.call, one.args).then(
      (answer) => (one.resolve(answer), true),
      (error: unknown) => {
        if (!isLimited(error)) return one.reject(error), true
        one.refused = error
        if (Date.now() - one.since >= LONGEST) return one.reject(error), false
        this.#line.push(one)
        this.#line.sort((a, b) => a.at - b.at)
        this.#later(error.retryAfterMs(false) ?? FIRST)
        return false
      },
    )
  }

  #later(least: number) {
    const until = Date.now() + Math.max(least, this.#wait) * (1 + Math.random() / 5)
    if (this.#timer && until <= this.#until) return
    clearTimeout(this.#timer)
    this.#until = until
    this.#timer = setTimeout(() => void this.#move(), until - Date.now())
    this.tell(true)
  }

  /** One goes first. Then more each time, so a long line is not refused at once again. */
  async #move() {
    this.#timer = undefined
    this.#moving = true
    this.#wait = Math.min(this.#wait * 2, GROWN)
    for (let many = 1; this.#line.length && !this.#timer; many *= 2) {
      const going = Promise.all(this.#line.splice(0, many).map((one) => this.#go(one)))
      // An answer can take long, such as that of a turn that is waited for.
      const taken = await Promise.race([going, new Promise<undefined>((done) => setTimeout(done, FIRST))])
      if (taken?.some(Boolean)) this.#wait = FIRST
    }
    this.#moving = false
    if (!this.#timer) this.tell(false)
  }
}

/** What the server holds back now. `tab`: this page's connection. `some`: calls or subscriptions of it. */
export type Limited = 'tab' | 'some' | undefined

/** Knows what the server refused for now, and tells when that changes. */
export class Limits {
  #tab = false
  #calls = false
  /** Subscriptions that are refused, by what they watch, and when to stop waiting for them. */
  #without = new Map<string, ReturnType<typeof setTimeout>>()
  #heard = new Set<() => void>()
  #told: Limited

  now = (): Limited => this.#told
  changes = (listener: () => void) => {
    this.#heard.add(listener)
    return () => void this.#heard.delete(listener)
  }
  /** Whether calls wait (`PatientClient`). */
  calls = (wait: boolean) => {
    this.#calls = wait
    this.#tell()
  }

  #tell() {
    const now = this.#tab ? 'tab' : this.#calls || this.#without.size ? 'some' : undefined
    if (now === this.#told) return
    this.#told = now
    for (const listener of this.#heard) listener()
  }
  #has(what: string) {
    clearTimeout(this.#without.get(what))
    this.#without.delete(what)
  }

  /** `transport`, listened to. */
  on(transport: Transport): Transport {
    return {
      open: (events) => {
        /** What each `watch…` call without an answer watches, by the call's id. */
        const asked = new Map<string, string>()
        let refused = false
        const read = (text: string) => {
          const id = /^\{"id":(\d+),/.exec(text)?.[1]
          const what = id && asked.get(id)
          if (id && what) {
            asked.delete(id)
            this.#has(what)
            if (text.length < 5_000 && /"code":"(?:rate_limited|subscription_limit)"/.test(text)) {
              const wait = Number(/"retryAfterMs":(\d+)/.exec(text)?.[1] ?? 0)
              this.#without.set(what, setTimeout(() => (this.#has(what), this.#tell()), FORGOTTEN + Math.min(wait, LONGEST)))
            }
          } else if (text.startsWith('{"hello"')) this.#tab = false
          // An error without a call's id answers the hello.
          else if (text.startsWith('{"error"')) this.#tab = refused = /"type":"rate_limit_error"/.test(text)
          else return
          this.#tell()
        }
        const socket = transport.open({
          open: () => events.open(),
          text: (text) => (read(text), events.text(text)),
          closed: (code) => {
            for (const what of [...this.#without.keys()]) this.#has(what)
            // It is something else that ended this one.
            if (!refused) this.#tab = false
            this.#tell()
            events.closed(code)
          },
        })
        return {
          send: (text) => {
            const [, id, what] = /^\{"id":(\d+),("call":"watch.*)$/s.exec(text) ?? []
            if (id && what) asked.set(id, what)
            socket.send(text)
          },
          close: () => socket.close(),
        }
      },
    }
  }
}
