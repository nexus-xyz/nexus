import type { CallArgs, EventName, Events, Method, Result } from '@shared/contract'
import type { CoreServerName } from '@shared/core'
import type { Transport } from '@shared/nexus-kit/protocol/client'
import type { SpeechLine, SpeechNews } from '@shared/speech'

/** What this build can do. Ask for the power, never for the kind of platform. */
export interface Powers {
  /** An engine on this computer that runs local sessions. */
  localEngine: boolean
  folderPicker: boolean
  /** Show a file in Finder, Explorer or Files. */
  revealInFolder: boolean
  newWindow: boolean
  /** The page draws under the window's title bar, and moves the window by its `.drag` areas. */
  ownTitleBar: boolean
  /** The system blurs what is behind the window, so it may be see-through. */
  glass: boolean
  /** The page signs the person in itself. False: the site around it does. */
  signIn: boolean
  /** The app opens without an account too: there is work that needs none. */
  withoutAccount: boolean
  /** A session with Nexus, the person's own agent. On the website, where its server has the agent service (docs/WEB.md). */
  nexus: boolean
  /** Allow Nexus a login, and change what it may be used for. The person's computer keeps the logins, so not on the website. */
  allowLogins: boolean
  /** A part of an open doc or site can be pressed, to comment on it (`app.pointInPage`). */
  pointing: boolean
  /** Films of a session's folder play in the app (`app.film.*`). */
  film: boolean
  /** The installed app: its tray, global shortcut, notifications and updates (`app.desktop.*`). */
  desktop: boolean
}

/**
 * The one door to everything outside the page. Electron implements it over the preload script, the browser over fetch
 * and WebSocket. Nothing else in the renderer may know which of the two it runs in.
 */
export interface Platform {
  kind: 'electron' | 'browser'
  os: 'mac' | 'windows' | 'linux'
  has: Powers
  call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Result<M>>
  on<E extends EventName>(event: E, listener: (payload: Events[E]) => void): () => void
  /** Runs now if the other side is there, and again each time it comes back. */
  onConnected(listener: () => void): () => void
  /** A way to connect to a server of the core protocol. The page never holds a token. */
  core(server: CoreServerName): Transport
  /** A connection to the speech service. The page gives sound and hears words; the address, with its token, stays out of its hands. */
  speech(tell: (news: SpeechNews) => void): Promise<SpeechLine>
  /** A port to the clock of the session's film (`ToFilm`, `FromFilm`). Null: there is none. */
  film(session: string): Promise<MessagePort | null>
  /** The website only: the person pasted Claude's token, which stays in this browser. It is in no contract, so no window of the desktop app can hold one. */
  pastePlan?(text: string): Promise<void>
  /** The app's own zoom, 0.5 to 2. */
  setZoom(factor: number): void
}
