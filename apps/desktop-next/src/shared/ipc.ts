// The wire between a window (renderer) and the host utility process. Each window gets its own MessagePort pair,
// created by main and handed to both ends, so streaming text never passes through the main process.

import type { BotsNews } from './botNews'
import type { ErrorSeen } from './errorReport'
import type { HostEventName, HostEvents, HostMethod } from './contract'
import type { CoreServerName } from './core'
import type { News } from './news'
import type { Late } from './stoodStill'

export type RpcRequest = { kind: 'req'; id: number; method: HostMethod; params?: unknown }
export type RpcResponse = { kind: 'res'; id: number; ok: true; value: unknown } | { kind: 'res'; id: number; ok: false; error: Refusal }
export type RpcPush = { [E in HostEventName]: { kind: 'push'; event: E; payload: HostEvents[E] } }[HostEventName]
/** A connection of the core protocol, with its port. Its frames never pass through this wire. */
export type RpcCore = { kind: 'core'; server: CoreServerName }
/** A way to the speech service, with its port (src/host/speech.ts). */
export type RpcSpeech = { kind: 'speech' }
/** What a window sends. */
export type ToHost = RpcRequest | RpcCore | RpcSpeech
/** What a window gets. */
export type FromHost = RpcResponse | RpcPush

/** Main → host (over process.parentPort). */
export type MainToHost =
  | { kind: 'attach'; windowId: number }
  | { kind: 'detach'; windowId: number }
  | { kind: 'config'; hostBinary: string | null; appVersion: string; packaged: boolean; /** The app whose place this build takes, by its id. */ replaces: string | null }
  /** Whether the administrator of this computer allows sessions on it. */
  | { kind: 'policy'; localSessions: boolean }
  /** The computer woke from sleep: a connection that looks open may be dead. */
  | { kind: 'woke' }
  /** The person quits: how many agents of this computer work? `at-work` answers it. */
  | { kind: 'at-work' }
  /** The person quits, and wants the agents of this computer to stop. `agents-stopped` answers it. */
  | { kind: 'stop-agents' }
  /** Asks for the folder of a session. `film-place` answers it. */
  | { kind: 'film-place'; id: number; session: string }
  /** What a tool gives back to the agent that asked (`tool`). `error`: the app could not do it, in plain words; `answer` then counts for nothing. */
  | { kind: 'tool-answer'; id: string; answer: unknown; error?: string }
  /** The person stopped the agent from the Browser. */
  | { kind: 'stop-session'; session: string }
  /** "Allow once" on a notification. */
  | { kind: 'allow'; session: string; request: string }
  /** The plan token that the person copied, or null when that is not what they copied. It goes to the host only. */
  | { kind: 'copied-token'; text: string | null }
  /** Answers `seal`. No text: these bytes are not ours to open. `off`: this computer cannot seal now. */
  | { kind: 'sealed'; id: number; text: string | null; off?: boolean }
  /** Answers `old-secret`. */
  | { kind: 'old-secret'; id: number; text: string | null }

/** The folder that a session works in, by its real path. `trusted`: the person said that its own settings may run. */
export interface FilmPlace {
  folder: string
  trusted: boolean
}

/** Host → main. */
export type HostToMain =
  | { kind: 'open-external'; url: string }
  | { kind: 'news'; news: News }
  /** The person's bots (src/shared/botWatch.ts). Said when something of them changed. */
  | { kind: 'bots'; news: BotsNews }
  /** Who is signed in: `scope` names them without a secret. Null: nobody. `fresh`: they signed in just now. `moved`: the
   *  same person went to another organization of theirs, and what works for them goes on. */
  | { kind: 'account'; scope: string | null; fresh: boolean; moved: boolean }
  | { kind: 'agents-stopped' }
  /** Answers `film-place`. Null: it is not on this computer. */
  | { kind: 'film-place'; id: number; place: FilmPlace | null }
  /** Null: the engine did not say. */
  | { kind: 'at-work'; count: number | null }
  /** Something broke here. */
  | { kind: 'error'; seen: ErrorSeen }
  /** A session's agent uses the Browser (src/main/web) or Video (src/main/film). `signIn`: a command on a cloud machine opens a sign-in page for the person (src/main/web/signIn.ts). */
  | { kind: 'tool'; feature: 'browser' | 'video' | 'signIn'; id: string; session: string; tool: string; args: unknown }
  /** It does not wait any more. */
  | { kind: 'tool-over'; id: string }
  /** The person says that they copied a plan's token. `copied-token` answers it. */
  | { kind: 'read-copied-token' }
  /** Seals the sign-in for this person, or opens it again. Only Electron's main process can (src/host/tokens.ts). */
  | { kind: 'seal'; id: number; open: boolean; text: string }
  /** Reads an item of the app whose place this one took. On a Mac only main has that app's name (src/main/earlier.ts). */
  | { kind: 'old-secret'; id: number; account: string }
  /** The sessions whose agents that app had at work when this one took its place. Said once for each start, also with none. */
  | { kind: 'agents-stopped-there'; sessions: { id: string; title: string; project: string | null }[] }
  /** Remote control is on, or off again: it may keep the computer awake (src/main/awake.ts). Said when it changes. */
  | { kind: 'remote-on'; on: boolean }
  | { kind: 'log'; level: 'info' | 'warn' | 'error'; message: string }
  /** This process did nothing for over 2 s (src/shared/stoodStill.ts). */
  | { kind: 'stood-still'; late: Late }

/**
 * Why a call failed, as plain data: an Error loses its own fields on the way to the page. Only these three cross, so a
 * body or a header of the answer, which may hold a secret, never does.
 */
export interface Refusal {
  message: string
  /** Gateway's `error.code`, or the engine's. */
  code?: string
  /** The HTTP status. 0: the server was not reached. */
  status?: number
}

export function refusalOf(error: unknown): Refusal {
  const { message, code, status } = (error ?? {}) as { message?: unknown; code?: unknown; status?: unknown }
  return { message: typeof message === 'string' && message ? message : String(error), ...(typeof code === 'string' && { code }), ...(typeof status === 'number' && { status }) }
}

/** The page's side: the same Error a call in a browser throws. */
export function refused(refusal: unknown): Error & { code?: string; status?: number } {
  // Electron puts its own words before what main said (`app.*`).
  if (refusal instanceof Error) {
    const said = refusal.message.replace(/^Error invoking remote method '[^']+': (\w*Error: )?/, '')
    return said === refusal.message ? refusal : new Error(said, { cause: refusal })
  }
  const { message, ...more } = refusalOf(refusal)
  return Object.assign(new Error(message), more)
}
