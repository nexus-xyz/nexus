import type { AgentStatus, McpServerChange, NotePlace, Org, Project, RewindSessionWithFilesAnswer, Schedule, UpdateEngineSettingsArgs } from '../../src/shared/nexus-kit/protocol/types'
import type { FakeSession } from './data'
import type { OwnBranch } from './mergeBack'
import type { Remote } from './git'
import type { FakeRepositories } from './notes'

/** What one server of the core protocol starts with: `nexus-protocol-fake`'s `setup`. */
export interface Setup {
  sessions?: FakeSession[]
  projects?: Project[]
  orgs?: Org[]
  start?: object
  /** The coding agents there and their plan accounts (the `agents` feature). */
  agents?: AgentStatus[]
  /** The scheduled sessions there, each with its prompt. */
  schedules?: { schedule: Schedule; prompt: string }[]
  /** The notes that Claude Code saved for the other agents. Without them, shared memory is off. */
  notes?: { text: string; place: NotePlace }[]
  /** The folder of each project there, by project: what `searchProjectFiles` finds before any session. */
  projectFolders?: Record<string, ProjectFolder>
}

/** A project's folder in the fake: `SetupWorkspace` of the conformance scenarios. */
export interface ProjectFolder {
  files: Record<string, { text: string; git?: 'tracked' | 'untracked' | 'ignored' }>
  /** False: the folder holds clones, not one repository. */
  repository?: boolean
  /** Its top-level folders that are repositories of their own. */
  repositories?: string[]
  /** The origin of each of those, as `owner/name`. */
  origins?: Record<string, string>
}

/** Everything a fake Nexus has. One file in worlds/ for each, and `?world=<file>` picks it. */
export interface World {
  /** Gateway: the cloud's sessions. */
  cloud?: Setup
  /** The engine on this computer. */
  local?: Setup
  /** False: nobody is signed in. */
  signedIn?: boolean
  /** How fast the agent works: 1 is like a person sees it, 0 is at once. */
  pace?: number
  /** Milliseconds before the session lists answer: a cold start to look at. */
  listDelay?: number
  /** A slow line: each answer of the REST API takes between a quarter of this and all of it, in ms, the same path the same time. */
  restDelay?: number
  /** The engine puts a session on that account with its next message, whatever the person picked. By session, once. */
  leaves?: Record<string, string>
  /** Milliseconds until the person approved what the app opened in their browser. Absent: they never do. */
  approves?: number
  /** The cloud server pushes the machines (the `machines` feature). */
  pushesMachines?: boolean
  /** A new cloud session waits for its machine, which takes so many milliseconds for each step (./slowStarts.ts). Needs
   *  `pushesMachines`. */
  startStep?: number
  /** Cloud sessions whose start waits until their person signs in, each with its agent (./signInWaits.ts). */
  signInWaits?: Record<string, string>
  /** Someone else's sessions, which this person only watches: the server tells nothing of their logins. */
  notTheirs?: string[]
  /** Set by the server for such a world: the login reached the machine of `session`. */
  loginArrives?(session: string): void
  /** The cloud still tells what waited in a session that failed, as held. */
  keepsWaiting?: boolean
  /** Cloud sessions whose history does not load the first time. */
  unread?: string[]
  /** Set by the server for such a world: a start over REST makes a session as well. Answers its id. */
  startsInCloud?(start: Record<string, string>): Promise<string>
  /** The engine clones, and tells the repositories of its projects (the `projects` feature). By project. */
  repositories?: Record<string, string[]>
  downloadRepos?: string[]
  /** The id of a cloud project that is not listed until somebody makes one. The engine's fake takes none later. */
  spare?: string
  /** More repositories that the organization linked on GitHub. */
  linked?: string[]
  /** The organizations that the cloud's core protocol takes. Another one's hello is refused for good.
   *  `opensAfter`: so many refusals, and then it takes everybody. Absent: it always did. */
  coreOrgs?: { of: string[]; opensAfter?: number }
  /** Gateway has the core protocol off for everybody: 503 for `/v1/core`. With it, or
   *  with `coreOrgs`, the cloud's sessions are there over REST (./routes/reads.ts). */
  coreOff?: boolean
  /** Gateway from before it deleted a cloud session with all that is stored of it: it does not say `canDelete`. */
  keepsHistory?: boolean
  /** Cloud sessions on a stored plan, for somebody who is not signed in as their person: they read, stop and delete. */
  personOnly?: string[]
  /** What the person set for the background service, one change after the other. */
  settings?: readonly Omit<UpdateEngineSettingsArgs, 'idempotencyKey'>[]
  /** The person's own MCP servers, one change after the other. */
  mcpServers?: readonly McpServerChange[]
  /** Shared notes of the person's own, after those of `local`. */
  ownNotes?: string[]
  /** The repositories that shared notes can be for, by their key. */
  noteRepositories?: FakeRepositories
  /** The git remote of a session's repository, by session. The engine's fake has none. */
  remotes?: Record<string, Remote>
  /** The own branch of a session with no parent, in a repository with no remote, by session (./mergeBack.ts). */
  branches?: Record<string, OwnBranch>
  /** What going back to a message does to the files. The engine's fake changes none. */
  filesBack?: RewindSessionWithFilesAnswer
  /** Features that this computer's engine is too old for. */
  lacks?: string[]
  /** The engine lets the person put a session on the organization's own key (./plans.ts). */
  ownKey?: true
  /** The engine lets Nexus's own agent go on with a session that waits for the plan (./plans.ts). */
  nexusGoesOn?: true
  /** The cloud takes files on a start that the person's plan pays for. */
  planAttachments?: true
  /** What the cloud can already do that an older one cannot. */
  cloudCan?: ('startNotes' | 'cancelStart' | 'terminalList')[]
  /** Cloud sessions whose machine is older than their server: it refuses some calls with `unknown_call`. */
  olderMachines?: string[]
  /** The account that a start names is signed out by the time it is sent. */
  accountGoes?: boolean
  /** What the REST routes answer from. Each domain keeps its own part here, and may change it. */
  rest?: Record<string, unknown>
}

/** What `resolveSessionStart` answers for these projects. */
export const start = (projects: string[]) => ({
  projects: Object.fromEntries(projects.map((id) => [id, { base: 'main' }])),
  person: { where: { kind: 'local' }, agent: 'claude', model: 'claude-opus-5-6', effort: 'high', mode: 'default', worktree: true },
  choices: {
    where: [{ kind: 'local' }, { kind: 'cloud' }],
    agent: ['claude', 'codex'],
    model: { claude: ['claude-opus-5-6', 'claude-sonnet-5-6', 'claude-haiku-5-5'], codex: ['gpt-5-codex'] },
    effort: ['low', 'medium', 'high'],
    mode: ['plan', 'default', 'acceptEdits', 'bypassPermissions'],
    provider: [],
    worktree: [true, false],
    base: ['main', 'release'],
  },
})

/** As Gateway answers for its projects: always a cloud machine of the session's own, so no worktree and no branch to start from. */
export const cloudStart = (projects: string[]) => {
  const { person, choices } = start(projects)
  return {
    projects: Object.fromEntries(projects.map((id) => [id, {}])),
    person: { ...person, where: { kind: 'cloud' }, worktree: false },
    choices: { ...choices, where: [{ kind: 'cloud' }], worktree: [false], base: [] },
  }
}

/** The fake calls each choice by its value. These are the names that a real server gives. */
export const NAMES: Record<string, string> = {
  local: 'This computer',
  cloud: 'Cloud',
  claude: 'Claude Code',
  codex: 'Codex',
  nexus: 'Nexus',
  'anthropic/claude-opus-5.6': 'Opus 5.6',
  'anthropic/claude-sonnet-5.6': 'Sonnet 5.6',
  'openai/gpt-5.4': 'GPT-5.4',
  'claude-opus-5-6': 'Opus 5.6',
  'claude-sonnet-5-6': 'Sonnet 5.6',
  'claude-haiku-5-5': 'Haiku 5.5',
  'gpt-5-codex': 'GPT-5 Codex',
  opencode: 'OpenCode',
  'claude-fable-5-2': 'Fable 5.2',
  'claude-opus-5-1': 'Opus 5.1',
  'claude-sonnet-5-1': 'Sonnet 5.1',
  'claude-haiku-4-5': 'Haiku 4.5',
  'gpt-5.4': 'GPT-5.4',
  'gpt-5.4-codex': 'GPT-5.4 Codex',
  'gpt-5.2': 'GPT-5.2',
  'kimi-k3': 'Kimi K3',
  'glm-5.1': 'GLM 5.1',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  xhigh: 'XHigh',
  max: 'Max',
  auto: 'Auto',
  plan: 'Plan only',
  default: 'Ask first',
  acceptEdits: 'Edit files',
  bypassPermissions: 'Do everything',
}
