import type { DesktopData, OtherConversation } from './computer'

// The engine on this computer: the background service that runs local sessions. The host finds it, starts it and signs
// it in. Everything else about it goes over the core protocol.

export type LocalState =
  | 'unsupported'
  /** The administrator of this computer allows no sessions on it (`AllowLocalCache`). It stays so until the next start. */
  | 'not-allowed'
  | 'signed-out'
  | 'no-service'
  /** There is no engine here, or only one that is too old. */
  | 'no-engine'
  | 'starting'
  /** The older app runs these sessions in its own process. */
  | 'held-by-gpui'
  | 'ready'
  /** The connection dropped, and the host connects again. */
  | 'offline'
  | 'refused'
  /** The engine is from before an app update and too old to talk to. It still works, and makes way when that is done. */
  | 'update-waits'

/** A newer engine waits for the running one to be done. */
export interface LocalUpdate {
  /** Empty: nothing, and it comes at the next quiet moment. */
  waitsFor: Holding[]
}

/** One thing that an update would end. The shape is that of the engine's own word for it, which comes (`engineUpdateChanged`). */
export interface Holding {
  /** An unknown one counts as `work`. */
  kind: 'turn' | 'question' | 'command' | 'terminal' | 'subagent' | 'wakeUp' | 'tool' | 'setup' | 'agentInstall' | 'work' | (string & {})
  session?: string | null
  title?: string | null
  since?: string | null
  /** In an organization that the person switched away from. Its sessions are not shown here, so nothing more is said. */
  elsewhere?: boolean
}

export interface LocalView {
  state: LocalState
  error: string | null
  update?: LocalUpdate
  /** Why the engine could not start. It stays while another try is on the way. */
  problem?: LocalProblem
  /** The person signed out, and the service could not remove the sign-in that it saved. It is tried again at each start. */
  signInLeft?: boolean
  /** The service's store of saved sign-ins and keys does not open, and never will. It can start a new one, on the person's yes. */
  storeBroken?: boolean
  /** So many sessions of the account that was signed in before have an agent that did not stop yet. The engine tries on. */
  stillRunning?: number
  /** The installed Nexus app saves its sessions in a way that this app is too old to read. They stay there. */
  missesInstalled?: boolean
}

export type EngineProblem =
  /** No installed Nexus to take the engine from (macOS and Windows). */
  | 'not-installed'
  | 'too-old'
  | 'no-permission'
  | 'disk-full'
  | 'path-too-long'
  | 'already-running'
  /** The program cannot run on this computer. */
  | 'wrong-program'
  | 'crashed'
  /** It ended before it listened. */
  | 'stopped'
  | 'no-answer'

export interface LocalProblem {
  why: EngineProblem
  /** The folder or file that was refused. */
  folder?: string
  /** The engine's last lines, and the file that has them all. Only shown on request. */
  details: string
  log: string
}

/** Which notes of shared memory the agents of a folder save and read. */
export type MemorySharing = 'off' | 'repository' | 'shared'

/** A local project's folder: whether its own agent settings load, and its shared memory. */
export interface FolderSettings {
  /** Null: never answered. Only `true` lets the folder's hooks and servers run. */
  trusted: boolean | null
  /** What the folder's settings would turn on, per agent, in words: `3 hooks, 1 MCP server`. Absent: nothing. */
  turnsOn: Partial<Record<string, string>>
  /** Null: could not be read. */
  memory: MemorySharing | null
}

/** A session that an agent asks to start, and that waits for the person. */
export interface StartRequest {
  id: string
  title: string
  prompt: string
  agent: string
  model: string | null
  /** The folder it would work in, by name. */
  workspace: string
  /** Where it runs when the person says yes. */
  location?: 'local' | 'cloud'
  /** The pull request that it would review. */
  review?: number
  /** "Don't ask again" can be offered. */
  canRemember: boolean
}

/** A coding agent as the engine finds it on this computer. */
export interface LocalAgent {
  agent: string
  installed: boolean
  version: string | null
}

/** A local bot's one session on this computer, and where each of its turns is in it, by the run's id and event seq. */
export interface LocalBotTurns {
  session: string
  generation: number
  turns: Record<string, { start: number; end?: number }>
}

export interface LocalApi {
  'local.agents': { params: void; result: LocalAgent[] }
  /** Null: this computer ran no turn of the bot. */
  'local.botTurns': { params: { bot: string }; result: LocalBotTurns | null }
  /** The sessions of this computer whose prompts or answers hold the words (3 letters or more), with the words around and the event they are in. */
  'local.search': { params: { query: string }; result: { session: string; seq: number; snippet: string }[] }
  /** Where each project of this computer is, by its id. */
  'local.projectFolders': { params: void; result: Record<string, string> }
  'local.startRequests': { params: { session: string }; result: StartRequest[] }
  'local.answerStart': { params: { session: string; request: string; choice: 'new' | 'here' | 'dismiss'; remember: boolean }; result: void }
  'local.folder': { params: { project: string }; result: FolderSettings }
  /** The project's folder when it is not on the disk anymore. Null: it is there, or nothing says where it is. */
  'local.folderGone': { params: { project: string }; result: string | null }
  'local.trustFolder': { params: { project: string; trusted: boolean }; result: void }
  /** Forgets every site that the agents' browser may use without asking, in each session and project of this computer. */
  'local.forgetSites': { params: void; result: void }
  'local.shareMemory': { params: { project: string; sharing: MemorySharing }; result: void }
  /** The person opened this session of this computer: what waited for that comes now (src/host/carry/points.ts). */
  'local.opened': { params: { session: string }; result: void }
  'local.retry': { params: void; result: void }
  /** How many agents work in each organization of the person's on this computer, by its slug or id: for the "2 running"
   *  beside it in the menus. Asked while a menu is open. */
  'local.liveRuns': { params: void; result: Record<string, number> }
  /** The person's press only: the engine that works stops, and the new one starts. */
  'local.updateNow': { params: void; result: void }
  'local.desktopData': { params: void; result: DesktopData }
  /** Conversations of other coding agents, newest first. Only for a page that found the setting on. */
  'local.history': { params: void; result: OtherConversation[] }
}

export interface LocalEvents {
  'local.state': LocalView
}

export type * from './computer'
