import { app, session, type Session, type WebContents } from 'electron'

// An artifact's script runs in a sandboxed frame of the app's own window, so it shares the window's session. WebRTC
// follows neither a page's policy nor the session's request filters, and a frame may move itself to another address.
// So the window's session reaches only what artifacts need: every other connection goes to a proxy that is not there,
// and WebRTC may not go around the proxy. Main's own requests use a session of their own (`fetchOutside`).

/** What the artifact server lets every artifact load: its script-src, style-src and font-src. */
const LIBRARIES = ['cdnjs.cloudflare.com', 'cdn.jsdelivr.net', 'cdn.tailwindcss.com', 'code.jquery.com', 'unpkg.com', 'fonts.googleapis.com', 'fonts.gstatic.com']
/** Spell-check dictionaries, which Chromium downloads on Linux. */
const DICTIONARIES = ['*.gvt1.com']
/** No proxy answers here. `<-loopback>` sends this computer's own addresses to it too. */
export const NOWHERE = 'socks5://127.0.0.1:1'

/** The origins of the frame addresses that the app itself asked for, once the proxy lets them through. */
const framed = new Set<string>()
let own: { session: Session; extra: string[] } | undefined
/** One change of the proxy rules at a time: a later one must not drop an origin that an earlier one adds. */
let queue: Promise<unknown> = Promise.resolve()
const pending = new Map<string, Promise<true>>()

/** The proxy rules for the window's session. */
export const proxyFor = (origins: Iterable<string>, extra: string[] = []) => ({
  proxyRules: NOWHERE,
  // `<-loopback>` goes first: after it, Chromium no longer lets a listed loopback host, such as the dev server, through.
  proxyBypassRules: ['<-loopback>', ...LIBRARIES, ...DICTIONARIES, ...[...origins].map((origin) => new URL(origin).host), ...extra].join(','),
})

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
  own = { session: target, extra }
  const applied = target.setProxy(proxyFor(framed, extra))
  queue = applied.catch(() => {})
  return applied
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
      .then(() => target.session.setProxy(proxyFor([...framed, origin], target.extra)))
      .then(() => (framed.add(origin), true as const))
      .finally(() => pending.delete(origin))
    pending.set(origin, applying)
    queue = applying.catch(() => {})
  }
  return applying
}

/** A request of main's own, outside the window's session and its rules. It still follows the computer's proxy. */
export const fetchOutside = (input: string, init?: RequestInit) => session.fromPartition('nexus-main', { cache: false }).fetch(input, init)
