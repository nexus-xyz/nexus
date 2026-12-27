import type { AuthState } from '@shared/contract'
import { type Gateway, GatewayError } from '@shared/gateway'
import type { SiteBoot } from '@shared/siteBoot'
import { ANOTHER_PERSON, ANOTHER_PERSON_CLOSE, APP_OFF } from '@shared/siteBoot'
import { type Transport, webSocketTransport } from '@shared/nexus-kit/protocol/client'
import { patient } from './patient'

// Who is signed in, on the Nexus website. The website's cookie says it, which this page cannot read: the website's own
// server puts the token on each call (docs/WEB.md, "Sign-in"). So the page asks, and asks again when a call is refused.

/** What Gateway says to someone who is signed in and may not be in this organization. */
const NO_ACCESS = ['not_a_member', 'invite_required', 'org_restricted']
/** The server's close code for a sign-in it does not take (docs/CORE-PROTOCOL.md). */
const REFUSED = 1008
/** A first answer that takes longer says so on the screen. */
const SLOW = 5_000
const LONGEST = 30_000

const shown = () =>
  new Promise<void>((done) => {
    if (typeof document === 'undefined' || !document.hidden) return done()
    const look = () => void (document.hidden || (document.removeEventListener('visibilitychange', look), done()))
    document.addEventListener('visibilitychange', look)
  })

export const noAccess = (error: unknown) => error instanceof GatewayError && error.status === 403 && NO_ACCESS.includes(error.code ?? '')

interface Options {
  /** Whose page this is, for the greeting of the live connection. */
  whose: Pick<SiteBoot, 'person' | 'org'>
  /** The page is of somebody who is not the one signed in here now: all of it goes. */
  startOver(): void
  /** The organization no longer has the app. */
  appOff?(): void
  /** Where the website's pages are: the origin with `/app`. */
  ui: string
  /** The person's id at Gateway. */
  met?(user: string): void
  /** A sign-in that ended while the page was open, and one that came back. */
  tell(auth: AuthState): void
  /** Between two tries while Nexus does not answer, in ms. */
  wait?: number
}

export class SiteSession {
  #asking: Promise<AuthState> | undefined
  /** Undefined until the first answer. */
  #last: AuthState | undefined
  /** The person signed out, here or in another tab. Only a new page of theirs opens this one again. */
  #left = false
  #returning = false
  /** Ends the wait between two tries. */
  #wake: (() => void) | undefined
  /** Their id at Gateway, once it was known. */
  user: string | undefined

  constructor(
    private readonly gateway: Pick<Gateway, 'account'>,
    private readonly options: Options,
  ) {}

  /** Who it is. It waits for an answer: a Nexus that is down is not a person who is signed out. The tries are spread
   *  out and grow, so the tabs that lost it together don't come back together. */
  async read(): Promise<AuthState> {
    const slow = setTimeout(() => this.#away('down'), SLOW)
    try {
      for (let wait = this.options.wait ?? 1_000, tries = 1; ; wait = Math.min(wait * 2, LONGEST), tries++) {
        // Nobody looks at a hidden tab, so it doesn't ask.
        await shown()
        try {
          const auth = await this.#ask()
          // They signed out in another tab while this one asked.
          return this.#left ? this.#last! : (this.#last = auth)
        } catch (error) {
          const { status, retryAfterMs: asked } = error instanceof GatewayError ? error : ({} as Partial<GatewayError>)
          const busy = status === 429
          const notBefore = Date.now() + (asked ?? 0)
          // One failure alone is often over at the next try.
          if (tries > 1 || busy) this.#away(busy ? 'busy' : 'down', asked ? notBefore : undefined)
          await this.#pause(asked ? asked * (1 + Math.random() / 2) : wait * (0.5 + Math.random()), notBefore)
        }
      }
    } finally {
      clearTimeout(slow)
    }
  }

  /** The person pressed "Try again". */
  again(): void {
    this.#wake?.()
  }

  #away(away: 'down' | 'busy', until?: number): void {
    // Only before the first answer: an open page says it in its own way (features/safety).
    if (this.#last === undefined) this.options.tell({ status: 'checking', away, ...(until && { until }) })
  }

  #pause(ms: number, notBefore: number): Promise<void> {
    return new Promise((done) => {
      const go = () => {
        clearTimeout(timer)
        this.#wake = undefined
        done()
      }
      const timer = setTimeout(go, ms)
      this.#wake = () => void (Date.now() >= notBefore && go())
    })
  }

  /** A call or the live connection was refused. One refusal alone can be about that call, so this asks who it is. */
  check(code?: string | null): void {
    if (code === ANOTHER_PERSON) return this.options.startOver()
    if (code === APP_OFF) return this.options.appOff?.()
    if (!this.#asking) void this.#counts()
  }

  /** Whether the sign-in still counts, and says so when it ended. A Nexus that is away says nothing about it. */
  async #counts(): Promise<boolean> {
    if (this.#last?.status !== 'signed-in') return false
    const auth = await this.#ask().catch(() => undefined)
    if (!auth || this.#last.status !== 'signed-in') return !auth
    this.#last = auth
    if (auth.status === 'signed-out') this.options.tell(auth)
    return auth.status === 'signed-in'
  }

  /** The person signed out: nothing of theirs stays on the screen or in memory. */
  leave(): void {
    this.#left = true
    this.options.tell((this.#last = { status: 'signed-out', leaves: true }))
  }

  /** The same person opened a new page, so they are signed in. */
  back(): void {
    this.#left = false
    if (this.#last?.status !== 'signed-out' || this.#returning) return
    // It waits for an answer: nobody looks at this tab, so nobody would ask again.
    this.#returning = true
    void this.read().then((auth) => {
      this.#returning = false
      if (auth.status === 'signed-in') this.options.tell(auth)
    })
  }

  /** The person came back to the tab. They may have signed out or in again in another one, or be somebody else. */
  retry(): void {
    if (this.#last?.status === 'signed-in') return this.check()
    if (this.#last?.status !== 'signed-out' || this.#left || this.#asking) return
    this.#ask().then(
      (auth) => {
        if (auth.status === 'signed-in') this.options.tell((this.#last = auth))
      },
      () => {},
    )
  }

  /** The core protocol through the website, which adds the token to the hello. */
  core(url: string, Socket?: typeof WebSocket): Transport {
    const transport = patient(webSocketTransport(url, Socket), { counts: () => this.#counts() })
    return {
      open: (events) => {
        const socket = transport.open({
          open: () => events.open(),
          text: (text) => events.text(text),
          closed: (code) => {
            if (code === ANOTHER_PERSON_CLOSE) return this.options.startOver()
            events.closed(code)
            if (code === REFUSED) this.check()
          },
        })
        let greeted = false
        return {
          send: (text) => {
            socket.send(greeted ? text : this.#greeting(text))
            greeted = true
          },
          close: () => socket.close(),
        }
      },
    }
  }

  /** The client's hello, and whose page says it. */
  #greeting(text: string): string {
    const { person, org } = this.options.whose
    const { hello } = JSON.parse(text) as { hello: object }
    return JSON.stringify({ hello: { ...hello, person, org } })
  }

  #ask(): Promise<AuthState> {
    const known = this.#last?.status === 'signed-in'
    return (this.#asking ??= this.gateway
      .account()
      .then((account): AuthState => {
        this.user = account.user ?? this.user
        if (this.user && !this.#left) this.options.met?.(this.user)
        return { status: 'signed-in', account: { ...account, ui: this.options.ui } }
      })
      .catch((error: unknown): AuthState => {
        if (noAccess(error)) return { status: 'signed-out', noAccess: true }
        if (error instanceof GatewayError && error.status === 401) return { status: 'signed-out', ...((known || this.#last === undefined) && { expired: true }) }
        throw error
      })
      .finally(() => (this.#asking = undefined)))
  }
}
