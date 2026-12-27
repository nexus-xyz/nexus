import { createHash, randomBytes, timingSafeEqual } from 'node:crypto'
import { createServer, type ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import type { SignInWay } from '@shared/contract'
import type { Gateway } from '@shared/gateway'

// Sign-in in the person's browser with nothing to type: an authorization code with PKCE, sent to this app at an address
// of this computer (RFC 8252, 7.3). Gateway takes that address for our client id only, and the website makes a code only
// after a press on its own page, because any program here could open that page too.

/** The one path of the address. Gateway names it as well (`desktopSignIn.redirectPath`), and it must be the same. */
const PATH = '/auth/callback'
/** As long as the website remembers a sign-in that began on its page. */
const TIME = 10 * 60_000

/** Where Gateway's sign-in page for this app is. Null: it does not say that it has one, so the person types a code. */
export async function browserPage(gateway: Gateway): Promise<string | null> {
  // An older Gateway answers here too, without the fact. One that does not answer has no code to type either.
  const about = await gateway.get<{ desktopSignIn?: { authorize?: unknown; redirectPath?: unknown } } | null>('/').catch(() => null)
  const { authorize, redirectPath } = about?.desktopSignIn ?? {}
  return redirectPath === PATH && typeof authorize === 'string' && /^(\/[\w-]+)+$/.test(authorize) ? gateway.base + authorize : null
}

export interface Answer {
  code: string
  verifier: string
  redirect: string
  /** Sends the browser on, so that the address with the code does not stay in its tab. */
  end(page: string): void
}

export interface Listener {
  url: string
  expiresAt: number
  /** The browser's one answer. Rejects when it is closed, or when the time is over. */
  answer: Promise<Answer>
  close(): void
}

const secret = () => randomBytes(32).toString('base64url')
/** Never throws, whatever `a` is: two texts of one length can have a different number of bytes. */
const same = (a: string, b: string) => {
  const [one, other] = [Buffer.from(a), Buffer.from(b)]
  return one.length === other.length && timingSafeEqual(one, other)
}

/** Listens for the answer of one sign-in, on 127.0.0.1 and a free port. */
export async function listen(page: string, asked: { client: string; clientId: string; way?: SignInWay }, time = TIME): Promise<Listener> {
  const verifier = secret()
  const state = secret()
  let took!: (answer: Answer) => void
  let failed!: (error: Error) => void
  const answer = new Promise<Answer>((resolve, reject) => ((took = resolve), (failed = reject)))
  // Who waits for it may not be there yet.
  answer.catch(() => {})

  let waiting: ServerResponse | undefined
  let port = 0
  const server = createServer((request, response) => {
    const refuse = (status: number) => void response.writeHead(status, { 'cache-control': 'no-store', connection: 'close' }).end()
    // The name in `Host` too: a website that points its own name at this computer is not the browser's answer.
    if (request.method !== 'GET' || request.headers.host !== `127.0.0.1:${port}`) return refuse(404)
    // Whatever a program sends here must not throw. `//` is no address.
    const at = URL.parse(request.url ?? '/', 'http://127.0.0.1')
    if (at?.pathname !== PATH) return refuse(404)
    const { searchParams } = at
    const code = searchParams.get('code')
    // Any program can call here. One without our state changes nothing: the true answer can still come.
    if (waiting || !code || !same(searchParams.get('state') ?? '', state)) return refuse(400)
    waiting = response
    clearTimeout(timer)
    // Nothing more is heard. This one connection stays until `end`.
    server.close()
    took({
      code,
      verifier,
      redirect,
      end: (to) => {
        if (!response.writableEnded) response.writeHead(303, { location: to, 'cache-control': 'no-store', 'referrer-policy': 'no-referrer', connection: 'close' }).end()
      },
    })
  })
  await new Promise<void>((resolve, reject) => void server.once('error', reject).listen(0, '127.0.0.1', resolve))
  port = (server.address() as AddressInfo).port
  const redirect = `http://127.0.0.1:${port}${PATH}`

  const stop = (why: string) => {
    clearTimeout(timer)
    server.close()
    // A browser that already answered still hears from `end` how it went.
    if (waiting) server.closeIdleConnections()
    else server.closeAllConnections()
    failed(new Error(why))
  }
  const timer = setTimeout(() => stop('Signing in took too long. Try again.'), time)

  const url = new URL(page)
  url.search = new URLSearchParams({
    client: asked.client,
    client_id: asked.clientId,
    redirect_uri: redirect,
    code_challenge: createHash('sha256').update(verifier).digest('base64url'),
    code_challenge_method: 'S256',
    state,
    ...(asked.way && { provider: asked.way }),
  }).toString()
  return { url: url.href, expiresAt: Date.now() + time, answer, close: () => stop('Sign-in cancelled.') }
}
