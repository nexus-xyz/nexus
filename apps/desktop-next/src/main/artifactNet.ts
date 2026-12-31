import { app, session, type Session, type WebContents } from 'electron'
import { goesDirect, startGate } from './artifactGate'

// An artifact's script runs in a sandboxed frame of the app's own window, so it shares the window's session. WebRTC
// follows neither a page's policy nor the session's request filters, and a frame may move itself to another address.
// So the window's session reaches only what artifacts need: every other connection goes to a proxy that lets nothing
// through, and WebRTC may not go around the proxy. Main's own requests use a session of their own (`fetchOutside`).
// An allowed host goes the way the computer goes there: straight through the bypass list, or, when the computer
// reaches it only through its own proxy, through a tunnel of the gate (./artifactGate.ts). A PAC script cannot do
// this: Chromium sends this computer's own addresses straight past any PAC script (measured in Electron 45).

/** What the artifact server lets every artifact load: its script-src, style-src and font-src. */
const LIBRARIES = ['cdnjs.cloudflare.com', 'cdn.jsdelivr.net', 'cdn.tailwindcss.com', 'code.jquery.com', 'unpkg.com', 'fonts.googleapis.com', 'fonts.gstatic.com']
/** Spell-check dictionaries, which Chromium downloads on Linux. */
const DICTIONARIES = ['*.gvt1.com']
/** No proxy answers here. `<-loopback>` sends this computer's own addresses to it too. Used until the gate runs. */
export const NOWHERE = 'socks5://127.0.0.1:1'
/** How often the routes follow a change of the computer's proxy settings. */
const REROUTE = 60_000

interface Own {
  session: Session
  extra: string[]
  /** The gate's port, once it runs. */
  gate?: number
  /** The rules last applied, to skip a change that changes nothing. */
  applied?: string
}

/** The origins of the frame addresses that the app itself asked for, once the proxy lets them through. */
const framed = new Set<string>()
let own: Own | undefined
/** One change of the proxy rules at a time: a later one must not drop an origin that an earlier one adds. */
let queue: Promise<unknown> = Promise.resolve()
const pending = new Map<string, Promise<true>>()
let timer: ReturnType<typeof setInterval> | undefined

const hostOf = (origin: string) => new URL(origin).host
/** The session that follows the computer's proxy settings. */
const outside = () => session.fromPartition('nexus-main', { cache: false })

/** The proxy rules for the window's session. `through`: allowed hosts that go through the gate, not straight. */
export const proxyFor = (origins: Iterable<string>, extra: string[] = [], gate?: number, through: ReadonlySet<string> = new Set()) => ({
  proxyRules: gate ? `http://127.0.0.1:${gate}` : NOWHERE,
  // `<-loopback>` goes first: after it, Chromium no longer lets a listed loopback host, such as the dev server, through.
  proxyBypassRules: ['<-loopback>', ...DICTIONARIES, ...[...LIBRARIES, ...[...origins].map(hostOf)].filter((host) => !through.has(host)), ...extra].join(','),
})

/** Whether the gate may open a tunnel to `host:port`: a library, or an origin that the app framed. */
export function mayTunnel(target: string) {
  if (LIBRARIES.some((host) => target === `${host}:443`)) return true
  return [...framed].some((origin) => {
    const { hostname, port } = new URL(origin)
    return target === `${hostname}:${port || 443}`
  })
}

/** The allowed hosts that the computer reaches only through its proxy. A host it cannot tell about goes straight, as before. */
async function throughProxy(hosts: string[]) {
  const direct = await Promise.all(hosts.map((host) => Promise.resolve().then(() => outside().resolveProxy(`https://${host}/`)).then(goesDirect, () => true)))
  return new Set(hosts.filter((_host, index) => direct[index] === false))
}

async function apply(target: Own, origins: string[]) {
  const through = target.gate ? await throughProxy([...LIBRARIES, ...origins.map(hostOf)]) : new Set<string>()
  const rules = proxyFor(origins, target.extra, target.gate, through)
  const key = `${rules.proxyRules} ${rules.proxyBypassRules}`
  if (key === target.applied) return
  await target.session.setProxy(rules)
  target.applied = key
}

/** The origin of an artifact's address, or null when it is not one. */
export function artifactOrigin(url: unknown): string | null {
  if (typeof url !== 'string' || url.length > 20_000 || !URL.canParse(url)) return null
  const { protocol, username, password, origin } = new URL(url)
  return protocol === 'https:' && !username && !password ? origin : null
}

/** Whether a frame may go to `url`: only to an origin that the app framed. */
export const isFramed = (url: string) => framed.has(artifactOrigin(url) ?? '')

/** Before `ready` work: the window's session reaches only artifacts. `extra`: hosts the app itself needs there, such as the dev server. */
export function guardArtifactSession(target: Session, extra: string[] = []) {
  const guard: Own = { session: target, extra }
  own = guard
  const applied = target.setProxy(proxyFor(framed, extra))
  // Then the gate takes the place of the proxy that is not there, and hosts behind the computer's proxy go through it.
  // Without the gate, the rules above stay.
  queue = applied
    .then(() => startGate(mayTunnel, (url) => outside().resolveProxy(url)))
    .then((port) => ((guard.gate = port), apply(guard, [...framed])))
    .catch(() => {})
  timer ??= setInterval(reroute, REROUTE)
  timer.unref?.()
  return applied
}

/** The computer may have moved to another network, or changed its proxy: send each allowed host its way again. */
function reroute() {
  const target = own
  if (!target?.gate) return
  queue = queue.then(() => apply(target, [...framed])).catch(() => {})
}

/** Before `ready`: pages make no DNS hints. A hint (`<link rel="dns-prefetch">`, or a link under `x-dns-prefetch-control`)
 * looks up its name without asking the proxy, so a frame's script could put data in the name (measured in Electron 45). */
export function guardDnsHints() {
  app.commandLine.appendSwitch('blink-settings', 'dnsPrefetchingEnabled=false')
}

/** WebRTC in a page of the window's session goes through the proxy or not at all. */
export function guardWebRtc(contents: WebContents) {
  if (own && contents.session === own.session) contents.setWebRTCIPHandlingPolicy('disable_non_proxied_udp')
}

/** The app is about to frame `url`. Its origin may load, and the frame may go there. Only the app's own pages call it. */
// The origin counts only after the proxy lets it through: a failed change leaves the frame without a way in, never
// with a way out. Frames of one origin that open together wait for the same change.
export async function allowFrame(url: unknown): Promise<boolean> {
  const origin = artifactOrigin(url)
  const target = own
  if (!origin || !target) return false
  if (framed.has(origin)) return true
  let applying = pending.get(origin)
  if (!applying) {
    applying = queue
      .then(() => apply(target, [...framed, origin]))
      .then(() => (framed.add(origin), true as const))
      .finally(() => pending.delete(origin))
    pending.set(origin, applying)
    queue = applying.catch(() => {})
  }
  return applying
}

/** A request of main's own, outside the window's session and its rules. It still follows the computer's proxy. */
export const fetchOutside = (input: string, init?: RequestInit) => outside().fetch(input, init)
