import { randomUUID } from 'node:crypto'
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http'
import { readFile } from 'node:fs/promises'
import { extname, join, normalize } from 'node:path'
import { Readable } from 'node:stream'
import { WebSocket, WebSocketServer } from 'ws'
import { type Owned, owned } from '../../src/shared/siteAddress'
import { inAgentList } from './agentPaths'
import { ANOTHER_PERSON, ANOTHER_PERSON_CLOSE, APP_OFF, PERSON_HEADER, type SiteBoot } from '../../src/shared/siteBoot'
import type { Fake } from '../fake/server'

// A small Nexus website around the built app, as docs/WEB.md asks of the real one: its own sign-in by a cookie, the
// document with the boot data and the security policy, the app's files, and the two relays that put the person's token
// on each call. The token is on this side only. Behind the relays stands a gate that takes no call without it, and
// behind the gate the fake Nexus. What the app does not draw is a plain page, "the website's own".

/** What the real website lists. */
export const OWNS: readonly Owned[] = [
  { pattern: '' },
  { pattern: '/sessions/:id', not: ['cloud'] },
  { pattern: '/sessions' },
  { pattern: '/sessions/cloud' },
  { pattern: '/sessions/cloud/:id' },
  { pattern: '/sessions/:id/pull/:number' },
  { pattern: '/projects/:id' },
  { pattern: '/nexus' },
  { pattern: '/settings/assistant' },
  { pattern: '/settings/assistant/:section' },
  { pattern: '/settings/cloud-policy' },
  { pattern: '/notifications' },
  { pattern: '/library' },
  { pattern: '/artifacts' },
  { pattern: '/pages' },
  { pattern: '/bots/:id', not: ['new', 'nexus'] },
  { pattern: '/settings/preferences' },
  { pattern: '/settings/connectors' },
  { pattern: '/skills' },
  { pattern: '/overview' },
  { pattern: '/settings/general' },
  { pattern: '/settings/data' },
  { pattern: '/settings/members' },
  { pattern: '/members' },
  { pattern: '/settings/teams' },
  { pattern: '/settings/teams/:slug' },
  { pattern: '/usage' },
  { pattern: '/usage/breakdown' },
  { pattern: '/usage/adoption' },
  { pattern: '/usage/calls' },
  { pattern: '/usage/coding-agents' },
  { pattern: '/usage/cloud' },
  { pattern: '/usage/artifacts' },
  { pattern: '/settings/budgets' },
  { pattern: '/settings/model-policy' },
  { pattern: '/settings/providers' },
  { pattern: '/models' },
  { pattern: '/models/providers' },
  { pattern: '/bots' },
  { pattern: '/settings/repositories' },
  { pattern: '/repositories' },
  { pattern: '/settings/design-systems' },
  { pattern: '/settings/audit' },
  { pattern: '/artifacts/:id', not: ['external'] },
  { pattern: '/pages/:id' },
  { pattern: '/board' },
  { pattern: '/board/:channel' },
  { pattern: '/settings/account' },
  { pattern: '/settings/subscriptions' },
  { pattern: '/settings/voice' },
  { pattern: '/settings/privacy' },
  { pattern: '/settings/instructions' },
  { pattern: '/settings/advanced' },
  { pattern: '/settings/memory' },
  { pattern: '/settings/shared-memory' },
  { pattern: '/settings/schedules' },
  { pattern: '/settings/cloud-machines' },
  { pattern: '/settings/cloud-sleep' },
  { pattern: '/settings/bot-rules' },
  { pattern: '/settings/connector-rules' },
  { pattern: '/settings/catalog' },
  { pattern: '/settings/skill-library' },
  { pattern: '/settings/skill-requests' },
]
/** What the real website names besides. The app shows no second way to what it draws. */
const LINKS = [
  { id: 'assistant', label: 'Assistant', path: '/agent', words: 'memory vault watches brief' },
  { id: 'sessions', label: 'All sessions', path: '/sessions', words: 'archived search list' },
  { id: 'computers', label: 'Synced computers', path: '/synced', words: 'devices laptop sessions' },
  { id: 'start-on-computer', label: 'Start on one of your computers', path: '/synced/new', words: 'remote laptop session' },
  { id: 'meetings', label: 'Meetings', path: '/meetings', words: 'calendar notes' },
  { id: 'apps', label: 'Apps', path: '/apps', words: 'connected' },
]
const ORGS = ['acme', 'beta-labs', 'sam']
const COOKIE = 'nexus_site'
const FILES = '/app/gpui-bundle'

/** Who can sign in. They are in the same organizations, and each has work of their own. */
const PEOPLE = { sam: { id: 'u_sam', name: 'Sam Example', email: 'sam@example.com' }, bo: { id: 'u_bo', name: 'Bo Example', email: 'bo@example.com' } }
type Who = keyof typeof PEOPLE

interface Person {
  who: Who
  visit?: string
  /** Where the fake keeps what is theirs: `default@ab12`. */
  world: string
  token: string
  /** Taken out of every organization. */
  out?: boolean
}

export interface Site {
  origin: string
  /** Every token of now: no page may ever hold one. */
  tokens(): string[]
  /** The cookie no longer counts, as after a sign-out elsewhere. Live connections end. */
  expire(): void
  /** The person is taken out of the organization. `quietly`: the live connections do not end, so only a call can tell. */
  takeOut(quietly?: boolean): void
  /** The live connections drop, as when the network blinks. */
  drop(): void
  /** While it is on, the relays answer with a server's own error page, and live connections drop. */
  broken: boolean
  /** The organizations that no longer have the app: the relays say `app_off`, and the app's pages say that Nexus is paused. */
  off: Set<string>
  /** It gives the app's page all the same, as a website that has not heard it yet. */
  stuck: boolean
  /** Nexus does not answer the website: 502, and no live connection. */
  away: boolean
  /** None of the app's own files comes: the way to them broke, and the rest of the website answers. */
  noFiles: boolean
  /** The live connection stays, and no answer of Nexus reaches the page. */
  mute: boolean
  /** Takes the app off an organization, as the website notices it on an open connection. */
  takeOff(org: string): void
  /** This many of the next live connections end as Nexus ends one whose hello came late: 1008, and no word. */
  late: number
  /** This many of the next answers of Nexus break off in the middle, as when a laptop sleeps. */
  cut: number
  /** The service has a question, and its first word comes so many ms later. */
  still: number
  /** The first words of an answer of Nexus come at once, and the rest so many ms later. */
  rest: number
  /** Whoever signs in made their account a moment ago. */
  fresh: boolean
  /** What went on to Nexus, and as whom: `sam GET /v1/orgs`. */
  asked: string[]
  close(): Promise<void>
}

const policy = (nonce: string) =>
  [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}'`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob: https:",
    "font-src 'self' data:",
    "connect-src 'self' wss://streaming.assemblyai.com",
    "frame-src 'self' https: http://127.0.0.1:*",
    "worker-src 'self' blob:",
    "media-src 'self' blob: data:",
    "object-src 'none'",
    "base-uri 'none'",
    "form-action 'self' https://github.com",
    "frame-ancestors 'none'",
  ].join('; ')

/** What the website calls a person to their own page: no id of Gateway's, and the same at every sign-in. */
const nameOf = ({ who, visit }: Person) => `p_${Buffer.from(visit ?? who).toString('hex')}`

const escaped = (text: string) => text.replace(/[<>&"]/g, (char) => `&#${char.charCodeAt(0)};`)
const plain = (title: string, body: string) =>
  `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><title>${escaped(title)}</title><body style="font:14px/1.6 system-ui;padding:32px"><h1>${escaped(title)}</h1>${body}</body></html>`

const document = (boot: SiteBoot, nonce?: string) => `<!doctype html>
<html lang="en">
<head>
${nonce ? `<script nonce="${nonce}">window.open = () => null</script>` : ''}
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, interactive-widget=resizes-content">
<meta name="robots" content="noindex">
<meta name="color-scheme" content="light dark">
<title>Nexus</title>
<style>html,body{margin:0;height:100%}#nexus-shell{position:fixed;inset:0;background:Canvas}</style>
<script type="application/json" id="nexus-boot">${JSON.stringify(boot).replace(/[<>&]/g, (char) => `\\u${char.charCodeAt(0).toString(16).padStart(4, '0')}`)}</script>
<script type="module" src="${FILES}/boot.js"></script>
</head>
<body><div id="nexus-shell" aria-busy="true" aria-label="Opening Nexus"></div><noscript>Nexus needs JavaScript. Turn it on, then reload this page.</noscript></body>
</html>`

/** What a sign-out on a page of the website does first (docs/WEB.md, "Sign-in"). */
const leaves = (person: string) => `document.querySelector('button').onclick = async () => {
  new BroadcastChannel('nexus.person').postMessage({ person: '${person}', out: true })
  await (await import('${FILES}/forget.js')).forget('${person}')
  location.assign('/app/sign-out')
}`

const TYPES: Record<string, string> = { '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.woff2': 'font/woff2', '.wasm': 'application/wasm', '.json': 'application/json' }

/** An address of this site. A browser drops tabs from an address, so `/<tab>/elsewhere` would leave it too. */
function inside(address: string): string | undefined {
  const at = URL.canParse(address, 'http://here') ? new URL(address, 'http://here') : undefined
  const path = at?.origin === 'http://here' ? at.pathname + at.search + at.hash : undefined
  return path?.startsWith('//') ? undefined : path
}
const bodyOf = async (request: IncomingMessage) => {
  const chunks: Buffer[] = []
  for await (const chunk of request) chunks.push(chunk as Buffer)
  return Buffer.concat(chunks)
}

export async function startSite({ fake, files, world = 'default', onboarding = false, port = 0, owns = OWNS }: { fake: Fake; files: string; world?: string; onboarding?: boolean; port?: number; owns?: readonly Owned[] }): Promise<Site> {
  const people = new Map<string, Person>()
  const live = new Set<WebSocket>()
  const asked: string[] = []
  const state = { broken: false, late: 0, cut: 0, still: 0, rest: 0, off: new Set<string>(), stuck: false, away: false, noFiles: false, mute: false, fresh: onboarding }

  const personOf = (request: IncomingMessage) => people.get(new RegExp(`(?:^|; )${COOKIE}=([^;]+)`).exec(request.headers.cookie ?? '')?.[1] ?? '')

  // ---- The gate: Nexus itself, which knows people by their token only.
  const worldOf = (token: string | undefined) => [...people.values()].find((person) => person.token === token)

  const http = createServer((request, response) => {
    answer(request, response).catch((error: unknown) => {
      // The person went on to another page: nobody waits for this one.
      if ((error as Error).name !== 'AbortError') console.error('site:', error)
      if (!response.headersSent) response.writeHead(502)
      response.end()
    })
  })

  async function answer(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url ?? '/', 'http://site')
    const { pathname, searchParams } = url
    const html = (status: number, text: string, headers: Record<string, string> = {}) => void response.writeHead(status, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store', ...headers }).end(text)
    const go = (to: string, headers: Record<string, string> = {}) => void response.writeHead(307, { location: to, 'cache-control': 'no-store', ...headers }).end()

    if (state.noFiles && pathname.startsWith(`${FILES}/assets/`)) return void response.destroy()
    if (pathname.startsWith(`${FILES}/`)) return file(files, pathname.slice(FILES.length), response)
    if (pathname === '/' || pathname === '/app') return go('/app/acme')
    if (pathname === '/app/sign-in') {
      const back = searchParams.get('redirect_url') ?? '/app/acme'
      if (request.method !== 'POST') return html(200, plain('Sign in to the website', `<form method="post">${Object.entries(PEOPLE).map(([who, { name }]) => `<button name="who" value="${who}">Continue as ${name.split(' ')[0]}</button>`).join(' ')}</form>`))
      const id = randomUUID()
      const who: Who = String(await bodyOf(request)) === 'who=bo' ? 'bo' : 'sam'
      people.set(id, { who, ...(onboarding && { visit: randomUUID().slice(0, 12) }), world: `${world}@${id.slice(0, 6)}`, token: `tok_${randomUUID()}` })
      return void response.writeHead(303, { location: inside(back) ?? '/app/acme', 'set-cookie': `${COOKIE}=${id}; HttpOnly; SameSite=Lax; Path=/` }).end()
    }
    if (pathname === '/app/sign-out') return go('/app/sign-in', { 'set-cookie': `${COOKIE}=; Path=/; Max-Age=0` })

    const person = personOf(request)
    const relay = /^\/app\/api\/(gateway|board)\/([^/]+)(\/.*)$/.exec(pathname)
    if (relay && state.broken) return html(502, plain('Bad gateway', 'secret-host-17'))
    if (relay) {
      const no = (status: number, code: string) => void response.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify({ error: { code, message: 'The website refused this call.' } }))
      // A page of another site can make a browser send the cookie, and can set neither of these.
      if (!ownPage(request) || !request.headers['x-nexus-client']) return no(403, 'cross_site')
      if (!person) return no(401, 'unauthorized')
      // The page can be older than the sign-in. One that does not say whose it is gets nothing either.
      if (request.headers[PERSON_HEADER] !== nameOf(person)) return no(403, ANOTHER_PERSON)
      if (person.out) return no(403, 'not_a_member')
      if (state.away) return no(502, 'gateway_unavailable')
      if (state.off.has(relay[2]!)) return no(403, APP_OFF)
      const path = relay[1] === 'board' ? `/board${relay[3]}` : relay[3]!
      // The agent service: only what is in the list, and nothing the browser wrote in another way.
      if (relay[1] === 'gateway' && path.startsWith('/agent/')) {
        if (!inAgentList(request.method!, path)) return no(404, 'not_found')
        asked.push(`${person.who} ${request.method} ${path}`)
        return forward(request, response, `/v1${path}${url.search}`, person.token, relay[2]!)
      }
      if (relay[1] === 'gateway' && !path.startsWith('/v1/')) return no(404, 'not_found')
      // The real one has no line for this way to the service either.
      if (path.startsWith('/v1/agent/')) return no(404, 'not_found')
      asked.push(`${person.who} ${request.method} ${path}`)
      return forward(request, response, path + url.search, person.token, relay[2]!)
    }

    const page = /^\/app\/([^/]+)(\/.*)?$/.exec(pathname)
    if (!person) return go(`/app/sign-in?redirect_url=${encodeURIComponent(pathname + url.search)}`)
    if (pathname === '/app/select-org') return html(200, plain('Choose an organization', ORGS.map((org) => `<p><a href="/app/${org}">${org}</a>`).join('')))
    // Their account, a page of the website's own with its own sign-out.
    if (pathname === '/app/settings/account') return html(200, plain('Your account', `<button>Sign out here</button><script type="module" src="/app/settings/sign-out.js"></script>`))
    if (pathname === '/app/settings/sign-out.js') return void response.writeHead(200, { 'content-type': 'text/javascript' }).end(leaves(nameOf(person)))
    if (!page || page[1] === 'settings') return html(200, plain('The website', escaped(pathname)))
    const org = page[1]!
    if (!ORGS.includes(org) || person.out) return html(403, plain(`You don't have access to ${org}`, '<p>Switch to one of yours, or ask an admin there to invite you.<p><a href="/app/select-org">Choose an account</a><p><a href="/app/sign-out">Sign out</a>'))
    const below = (page[2] ?? '').replace(/\/$/, '')
    if (!owned(below, owns)) return html(200, plain("The website's own page", `<p id="page">${escaped(below)}<p><a href="/app/${org}">Back to the app</a>`))
    if (state.off.has(org) && !state.stuck) return html(503, plain('Nexus is paused for a moment', `<p><a href="">Try again</a>`))
    const boot: SiteBoot = { v: 1, person: nameOf(person), org, base: '/app', gateway: `/app/api/gateway/${org}`, core: `/app/api/core/${org}`, agent: `/app/api/gateway/${org}`, ...(org !== 'sam' && { board: `/app/api/board/org_${org}` }), ...(state.fresh && { fresh: true as const }), links: LINKS.map((one) => ({ ...one, path: `/app/${org}${one.path}` })), signIn: '/app/sign-in', signOut: '/app/sign-out', owns }
    const nonce = randomUUID()
    // Approval comes from the fake. Keep the person's own browser away from external sign-ins.
    html(200, document(boot, onboarding ? nonce : undefined), { 'content-security-policy': policy(nonce), 'cache-control': 'private, no-cache', 'x-content-type-options': 'nosniff', 'referrer-policy': 'strict-origin-when-cross-origin' })
  }

  /** From the relay through the gate. */
  async function forward(request: IncomingMessage, response: ServerResponse, path: string, token: string, org: string) {
    const known = worldOf(token)
    if (!known) return void response.writeHead(401).end()
    const { cookie: _cookie, host: _host, connection: _connection, 'content-length': _length, 'accept-encoding': _encoding, ...headers } = request.headers
    const body = ['GET', 'HEAD'].includes(request.method!) ? undefined : new Uint8Array(await bodyOf(request))
    const stop = new AbortController()
    response.on('close', () => stop.abort())
    const answered = await fetch(`${fake.origin}/w/${known.world}${path}`, { method: request.method, headers: { ...(headers as Record<string, string>), authorization: `Bearer ${token}`, 'x-fake-org': org }, body, signal: stop.signal })
    if (path === '/v1/tenants/me' && answered.ok) {
      const me = (await answered.json()) as object
      return void response.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify({ ...me, user: PEOPLE[known.who] }))
    }
    if (path === '/v1/agent/ask' && state.still) await new Promise((next) => setTimeout(next, state.still))
    const kept = Object.fromEntries(['content-type', 'etag', 'date'].flatMap((name) => (answered.headers.get(name) ? [[name, answered.headers.get(name)!]] : [])))
    response.writeHead(answered.status, { ...kept, 'cache-control': 'no-store' })
    // The page loses it. The service goes on by itself.
    if (path === '/v1/agent/ask' && state.cut > 0) setTimeout(() => response.destroy(), (state.cut--, 300))
    if (path === '/v1/agent/ask' && state.rest && answered.body) {
      let { rest } = state
      try {
        for await (const part of answered.body as unknown as AsyncIterable<Uint8Array>) {
          response.write(part)
          await new Promise((next) => setTimeout(next, rest))
          rest = 0
        }
      } catch {
        // The page left it.
      }
      return void response.end()
    }
    if (answered.body) Readable.fromWeb(answered.body as never).on('error', () => response.end()).pipe(response)
    else response.end()
  }

  // ---- The core protocol: the relay adds the token to the hello, and moves every other frame as it is.
  const sockets = new WebSocketServer({ noServer: true })
  http.on('upgrade', (request, socket, head) => {
    if (state.broken || state.away) return socket.destroy()
    if (!/^\/app\/api\/core\/[^/]+$/.test(request.url ?? '') || !ownPage(request)) return socket.destroy()
    sockets.handleUpgrade(request, socket, head, (page) => {
      const person = personOf(request)
      if (!person || person.out || state.off.has(request.url!.split('/').at(-1)!)) return page.close(1008)
      if (state.late > 0) return state.late--, page.close(1008)
      live.add(page)
      const server = new WebSocket(`${fake.origin.replace('http', 'ws')}/w/${person.world}/v1/core`)
      const waiting: string[] = []
      const org = request.url!.split('/').at(-1)
      let greeted = false
      const send = (frame: string) => {
        if (greeted) return server.send(frame)
        greeted = true
        const said = JSON.parse(frame) as { hello?: { person?: string; org?: string } }
        if (!said.hello || 'token' in said.hello) return page.close(1008)
        const { person: whose, org: where, ...hello } = said.hello
        if (whose !== nameOf(person)) return page.close(ANOTHER_PERSON_CLOSE)
        if (where !== org) return page.close(1008)
        asked.push(`${person.who} live`)
        server.send(JSON.stringify({ hello: { ...hello, token: person.token } }))
      }
      page.on('message', (data) => (server.readyState === WebSocket.OPEN ? send(String(data)) : waiting.push(String(data))))
      server.on('open', () => waiting.splice(0).forEach(send))
      server.on('message', (data) => state.mute || page.send(String(data)))
      server.on('close', () => page.close())
      server.on('error', () => page.close())
      page.on('close', () => (live.delete(page), server.close()))
    })
  })

  const ownPage = (request: IncomingMessage) => {
    const { origin, 'sec-fetch-site': from } = request.headers
    return (from === undefined || from === 'same-origin') && (origin === undefined || origin === `http://${request.headers.host}`)
  }

  await new Promise<void>((resolve, reject) => http.once('error', reject).listen(port, '127.0.0.1', resolve))
  const end = () => live.forEach((page) => page.close(1008))
  return Object.assign(state, {
    origin: `http://127.0.0.1:${(http.address() as { port: number }).port}`,
    tokens: () => [...people.values()].map(({ token }) => token),
    expire: () => (people.clear(), end()),
    takeOut: (quietly = false) => (people.forEach((person) => (person.out = true)), quietly || end()),
    takeOff: (org: string) => (state.off.add(org), end()),
    drop: () => live.forEach((page) => page.terminate()),
    asked,
    async close() {
      live.forEach((page) => page.terminate())
      http.closeAllConnections()
      await new Promise((resolve) => http.close(resolve))
    },
  })
}

async function file(folder: string, path: string, response: ServerResponse) {
  const body = await readFile(join(folder, normalize(path).replace(/^([/\\]|\.\.)+/, ''))).catch(() => undefined)
  // boot.js and forget.js have the same name in every build, so a browser asks each time. The others have a hash in theirs.
  response.writeHead(body ? 200 : 404, { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'x-content-type-options': 'nosniff', 'cache-control': path.startsWith('/assets/') ? 'max-age=31536000, immutable' : 'max-age=0, must-revalidate' })
  response.end(body)
}
