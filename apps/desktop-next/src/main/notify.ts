import { app, type BrowserWindow, nativeImage, Notification } from 'electron'
import type { MessageNotice } from '@shared/contract'
import type { News, SessionNews } from '@shared/news'
import { onNews, person, sessions } from './news'
import { Moments } from './news-rules'
import { tell as tellHost } from './host'
import { buttons, hears, wanted, words, type Moment } from './notify-rules'
import { prefs, setPrefs } from './prefs'
import { appWindows, ask, lookingAt, tellFront } from './windows'

// Notifications of the system, and the number on the app's icon.

/** A session that ends and starts again within this time (a queued message) did not finish. */
const SETTLE = 1_200

const moments = new Moments()
/** What shows now, by session. A newer one takes the older one's place. */
const shown = new Map<string, { notification: Notification; prompt?: string }>()

function hear(news: News) {
  badge(news.sessions)
  for (const moment of moments.read(news, person(), Date.now())) tell(moment)
  // Answered here or somewhere else: its notification has nothing to ask any more.
  // The lists never hold the Browser's own question, so they cannot say it was answered: seen() closes that one.
  for (const [id, { prompt, notification }] of shown) if (prompt && prompt !== BROWSER && !moments.waits(id, prompt)) notification.close()
}

function tell(moment: Moment) {
  if (moment.kind === 'needsYou') return show(moment)
  const { id } = moment.session
  const whose = person()
  setTimeout(() => {
    if (person() !== whose) return
    const now = sessions().find((one) => one.id === id)
    if (now && !now.busy && now.waiting === 0 && !now.settling) show(moment)
  }, SETTLE)
}

function show(moment: Moment) {
  const { id } = moment.session
  if (!wanted(moment, prefs().notify, Date.now()) || lookingAt(id)) return
  const path = `/session/${encodeURIComponent(id)}`
  const { title, body } = words(moment)
  // The person is in the app, at another session: a line inside the window is enough. It is also all there is where
  // the system shows no notifications.
  if (appWindows().some(inFront)) return tellFront({ kind: 'notice', title, description: body, path })
  const open = () => ask({ kind: 'path', path })
  // Buttons show on macOS only: Electron has none elsewhere, and a click on the notification opens the session.
  const actions = buttons(moment).map((button) => ({
    text: LABELS[button],
    run:
      button === 'allow'
        ? () => tellHost({ kind: 'allow', session: id, request: (moment as Extract<Moment, { kind: 'needsYou' }>).prompt })
        : button === 'mute'
          ? () => setPrefs({ notify: { muted: [...new Set([...prefs().notify.muted, id])] } })
          : open,
  }))
  if (!push(id, { title, body }, open, moment.kind === 'needsYou' ? moment.prompt : undefined, actions)) tellFront({ kind: 'notice', title, description: body, path })
}

const BROWSER = 'browser'
const LABELS = { allow: 'Allow once', open: 'Open', answer: 'Answer', review: 'Review', mute: 'Mute' }

function push(key: string, { title, body, sound }: { title: string; body: string; sound?(): void }, open: () => void, prompt?: string, actions: { text: string; run(): void }[] = []): boolean {
  if (!Notification.isSupported()) return false
  shown.get(key)?.notification.close()
  // `timeoutType: never` only for what waits on the person.
  const notification = new Notification({ title, body, silent: !!sound, timeoutType: prompt ? 'never' : 'default', urgency: prompt ? 'critical' : 'normal', actions: actions.map(({ text }) => ({ type: 'button' as const, text })) })
  const gone = () => void (shown.get(key)?.notification === notification && shown.delete(key))
  if (sound) notification.on('show', () => {
    if (shown.get(key)?.notification === notification) sound()
  })
  notification.on('click', () => {
    gone()
    open()
  })
  // Electron 45 hands the index in the event's details; older builds as the second argument.
  notification.on('action', (details, index) => {
    gone()
    actions[(details as { actionIndex?: number }).actionIndex ?? index]?.run()
  })
  notification.on('close', gone)
  notification.on('failed', gone)
  // Without this list the click handler can be collected with the notification.
  shown.set(key, { notification, prompt })
  notification.show()
  return true
}

/** Somebody else is signed in, or nobody: what was told to the person before goes away. */
export function dropNotices() {
  shown.forEach(({ notification }) => notification.close())
  told.clear()
}

/** The person came to a session: what told of it goes away. */
export function seen(session: string | null) {
  if (session && lookingAt(session)) shown.get(session)?.notification.close()
}
/** The agent needs a yes for the Browser. Main asks for that itself, so the lists do not know of it. */
export function tellOfAsk(session: string, body: string) {
  const one = sessions().find(({ id }) => id === session)
  const about: Moment = { kind: 'needsYou', session: one ?? ({ id: session, title: 'Nexus', project: null } as SessionNews), prompt: BROWSER, summary: body }
  if (!wanted(about, prefs().notify, Date.now()) || lookingAt(session)) return
  const path = `/session/${encodeURIComponent(session)}`
  const said = words(about)
  if (appWindows().some(inFront) || !push(session, said, () => ask({ kind: 'path', path }), BROWSER)) tellFront({ kind: 'notice', title: said.title, description: said.body, path })
}
/** A pull request changed (the page watches, and says whether the agent was already sent it). */
export function tellPull({ session, title, body, path }: { session: string; title: string; body: string; path: string }) {
  const { notify } = prefs()
  if ([session, title, body, path].some((one) => typeof one !== 'string') || !path.startsWith('/session/')) return
  if (notify.pull === 'off' || !hears(notify, sessions().find(({ id }) => id === session)?.server, Date.now()) || notify.muted.includes(session) || lookingAt(session)) return
  const words = { title: title.slice(0, 120), body: body.slice(0, 300) }
  const open = () => ask({ kind: 'path', path })
  const mute = () => setPrefs({ notify: { muted: [...new Set([...prefs().notify.muted, session])] } })
  if (appWindows().some(inFront) || !push(`pr:${session}`, words, open, undefined, [{ text: LABELS.mute, run: mute }])) tellFront({ kind: 'notice', title: words.title, description: words.body, path })
}
/** Messages already told: every window hears the same ones. */
const told = new Set<string>()
export function tellMessage({ id, channel, thread, title, body }: MessageNotice) {
  if ([id, channel, title, body].some((one) => typeof one !== 'string') || (thread !== undefined && typeof thread !== 'string') || told.has(id)) return
  told.add(id)
  if (told.size > 500) told.delete(told.values().next().value!)
  const { pausedUntil } = prefs().notify
  if ((pausedUntil !== null && pausedUntil > Date.now()) || showsChannel(channel, thread)) return
  const query = new URLSearchParams({ message: id })
  if (thread) query.set('thread', thread)
  const path = `/channel/${encodeURIComponent(channel)}?${query}`
  const words = { title: title.slice(0, 120), body: body.slice(0, 300) }
  const open = () => ask({ kind: 'path', path })
  const sound = () => tellFront({ kind: 'message' })
  if (appWindows().some(inFront) || !push(`channel:${channel}`, { ...words, sound }, open)) {
    tellFront({ kind: 'message', popup: { id, channel, thread, ...words } })
  }
}
const inFront = (win: BrowserWindow) => win.isVisible() && !win.isMinimized() && win.isFocused()
/** Whether the person looks at this channel in some window. */
const showsChannel = (channel: string, thread?: string) =>
  appWindows().some((win) => {
    if (!inFront(win)) return false
    const [path, query] = (win.webContents.getURL().split('#')[1] ?? '').split('?')
    return path === `/channel/${encodeURIComponent(channel)}` && (!thread || new URLSearchParams(query).get('thread') === thread)
  })
export function readChannel(channel: string) {
  if (showsChannel(channel)) shown.get(`channel:${channel}`)?.notification.close()
}

export const tryNotification = () => push('try', { title: 'Nexus', body: 'Nexus notifications look like this.' }, () => {})

let count = 0
function badge(all: readonly SessionNews[]) {
  const next = all.filter(({ waiting, archived }) => waiting > 0 && !archived).length
  if (next === count) return
  count = next
  if (process.platform === 'win32') overlay()
  else app.setBadgeCount(count)
}
/** Windows has no number: a dot on the taskbar button. */
function overlay() {
  const label = count > 0 ? `${count} ${count === 1 ? 'session needs' : 'sessions need'} input` : ''
  for (const win of appWindows()) win.setOverlayIcon(count > 0 ? dot() : null, label)
}
const dot = () => {
  const size = 32
  const pixels = Buffer.alloc(size * size * 4)
  for (let at = 0; at < size * size; at++) {
    const away = Math.hypot((at % size) - 15.5, Math.floor(at / size) - 15.5)
    const alpha = Math.max(0, Math.min(1, 13 - away))
    // Blue, green, red, alpha, with the alpha already in the colours.
    pixels.set([0x3d, 0x57, 0xe0, 0xff].map((channel) => Math.round(channel * alpha)), at * 4)
  }
  return nativeImage.createFromBitmap(pixels, { width: size, height: size, scaleFactor: 2 })
}

export function startNotify() {
  onNews(hear)
  app.on('browser-window-created', () => process.platform === 'win32' && count > 0 && setImmediate(overlay))
  // A click is heard only while the app runs: what stayed behind would answer nothing.
  app.on('will-quit', dropNotices)
}
