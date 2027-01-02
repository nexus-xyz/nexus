import type { NexusLink } from '../links'

// What only the installed app has: its windows, the tray, the global shortcut, notifications and updates. Main answers
// it. A browser has none of it: ask `platform().has.desktop` first.

/** The choices main needs also while no window is open. They live in its own file, not in the page's storage. */
export interface DesktopPrefs {
  /** Opens Ask Nexus from any app, as `Alt+Space`. Null: off. */
  shortcut: string | null
  openAtLogin: boolean
  /** No window at launch. */
  startHidden: boolean
  /** The computer does not go to sleep while an agent on it works. */
  keepAwake: boolean
  /** While the computer is kept awake, the screen stays on too. */
  keepDisplayOn: boolean
  /** Sessions with their own say: awake for any of their work, or never. The rest follow `keepAwake`. */
  keepAwakeSessions: Record<string, 'always' | 'never'>
  /** While Remote control is on, the computer stays awake so a phone always reaches it: on a laptop, while on power. */
  keepAwakeRemote: boolean
  /** Quitting leaves this computer's agents at work, and does not ask. */
  keepAgents: boolean
  /** The Browser opens when the agent starts a server. */
  openServers: boolean
  notify: NotifyPrefs
  updates: { automatic: boolean; channel: 'stable' | 'beta' }
  /** The first run: the step it is on, or `done`. Absent: nobody has started it here. */
  onboarding: 'plan' | 'github' | 'work' | 'done' | null
  /** The size the person left Ask Nexus at. */
  panel: { width: number; height: number } | null
}
export interface NotifyPrefs {
  /** False: no session tells anything, whatever the kinds below say. */
  sessions: boolean
  /** Sessions that run elsewhere tell the same moments. */
  servers: boolean
  /** The person's bots tell when they need the person or fail, as `needsYou` and `failed` say. */
  bots: boolean
  needsYou: boolean
  finished: boolean
  failed: boolean
  /** Changes to a pull request: those the agent was not sent, every one, or none. */
  pull: 'untaken' | 'every' | 'off'
  /** No notification before this time, in ms since 1970. */
  pausedUntil: number | null
  /** Sessions and bots that tell nothing, except when they need the person. */
  muted: string[]
}
export type PrefsChange = Partial<Omit<DesktopPrefs, 'notify' | 'updates'>> & { notify?: Partial<NotifyPrefs>; updates?: Partial<DesktopPrefs['updates']> }

export type UpdateState =
  /** This build has no address to look for updates at. */
  | { phase: 'off' }
  | { phase: 'idle'; checkedAt: number | null }
  | { phase: 'checking' }
  | { phase: 'downloading'; version: string; percent: number }
  | { phase: 'ready'; version: string; /** Markdown. */ notes: string | null }
  /** The app cannot install it (a .deb): the person downloads it. */
  | { phase: 'available'; version: string; notes: string | null }
  | { phase: 'error'; message: string; checkedAt: number | null }

export interface DesktopState {
  prefs: DesktopPrefs
  /** False: closing the last window quits. */
  tray: boolean
  /** Why the global shortcut does not work now. */
  shortcutError: string | null
  /** Whether `nexus://` links open this app. */
  links: boolean
  update: UpdateState
  /** The update channels that this build can choose from. */
  channels: DesktopPrefs['updates']['channel'][]
  /** The app only says that there is a new version, and the person installs it (a .deb). */
  updatesByHand: boolean
}

/** What main asks a window to do: a notification, a tray row or a link brought the person here. */
export type OpenRequest =
  | { kind: 'path'; path: string }
  /** The id of a command (models/registry). */
  | { kind: 'command'; command: string }
  | { kind: 'link'; link: NexusLink }
  | { kind: 'notice'; title: string; description?: string; /** Where its Open button goes. */ path?: string }

export interface DesktopApi {
  'app.desktop.state': { params: void; result: DesktopState }
  /** Answers the state after the change. */
  'app.desktop.setPrefs': { params: PrefsChange; result: DesktopState }
  /** The page draws and listens. Answers what waited for it. */
  'app.desktop.ready': { params: void; result: OpenRequest[] }
  /** How many files of this window hold unsaved text, and whether this computer keeps it. */
  'app.desktop.unsaved': { params: { count: number; kept: boolean }; result: void }
  /** Whether a note of this page is not on disk yet. Sent when it changes. */
  'app.desktop.waiting': { params: { waiting: boolean }; result: void }
  /** After `app.desktop.saving` with the same id: the page has saved, and `failed` files are not on disk. */
  'app.desktop.saved': { params: { id: number; failed: number }; result: void }
  /** After `app.desktop.stopping`: this window's messages are with the engine, or wait for the person. */
  'app.desktop.held': { params: void; result: void }
  /** The session on this window's screen: no notification tells of it while the person looks at it. */
  'app.desktop.showing': { params: { session: string | null }; result: void }
  /** While the person presses a new global shortcut, the old one must not fire. */
  'app.desktop.recordShortcut': { params: { on: boolean }; result: void }
  /** From Ask Nexus: shows `path` in the app's window, and closes the panel. */
  'app.desktop.openInApp': { params: { path: string }; result: void }
  /** Makes this the app that opens `nexus://` links. */
  'app.desktop.claimLinks': { params: { on: boolean }; result: DesktopState }
  /** Whether commits made in sessions name Nexus as co-author, after setting it to `on`. It is in the person's git settings. */
  'app.desktop.coAuthor': { params: { on?: boolean }; result: { on: boolean } }
  'app.desktop.closePanel': { params: void; result: void }
  'app.desktop.quit': { params: void; result: void }
  'app.desktop.checkForUpdates': { params: void; result: void }
  'app.desktop.restartToUpdate': { params: void; result: void }
  'app.desktop.downloadUpdate': { params: void; result: void }
  /** Shows a notification now, so the person sees what they look like and the system can ask for permission. */
  /** A pull request's news, seen by the window that watches. `path` opens it. */
  'app.desktop.tellPull': { params: { session: string; title: string; body: string; path: string }; result: void }
  'app.desktop.tryNotification': { params: void; result: { shown: boolean } }
  /** A message of Channels that is addressed to the person. Each `id` is told once, whichever window says it. */
  'app.desktop.tellMessage': { params: { id: string; channel: string; thread?: string; title: string; body: string }; result: void }
  /** The person opened this channel: what told of it goes away. */
  'app.desktop.readChannel': { params: { channel: string }; result: void }
}

export interface DesktopEvents {
  'app.desktop.changed': DesktopState
  'app.desktop.open': OpenRequest
  /** The app quits and stops this computer's agents. The page answers with `app.desktop.held`. */
  'app.desktop.stopping': void
  /** The page is about to go: it saves what waits, then answers with `app.desktop.saved`. */
  'app.desktop.saving': { id: number }
}
