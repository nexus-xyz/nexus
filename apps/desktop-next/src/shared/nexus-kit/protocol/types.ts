// Generated from crates/nexus-protocol/protocol.json by src/protocol/generate.ts. Do not edit.
// Regenerate: NEXUS_WRITE_PROTOCOL=1 npx vitest run packages/kit/src/protocol
/* eslint-disable */

/** The protocol version these types describe. */
export const PROTOCOL_VERSION = 2 as const;

/** `accountChanged`: organizations and projects, in the same way as `sessionsChanged`. */
export type AccountChanged = {
  reset?: boolean;
  more?: boolean;
  orgs?: Org[];
  projects?: Project[];
  removedOrgs?: string[];
  removedProjects?: string[];
};

export type AccountState = "signedIn" | "apiKey" | "signedOut" | "unknown" | (string & {});

export type ActionTier = "read" | "reversible" | "confirm" | (string & {});

export type AddNoteArgs = {
  text: string;
  place: NotePlace;
  idempotencyKey: string;
};

export type AddProjectArgs = {
  /** The folder's full path on the engine's computer. `~` stands for the person's home folder. */
  folder: string;
  /**
   * The person picked this folder themselves, so the engine trusts it unless they said no before. Absent: it asks,
   * as for any folder. An app never sets it for a folder that an agent named. The engine takes it only from an app
   * on its own computer.
   */
  picked?: boolean;
  idempotencyKey: string;
};

/**
 * `agent`, `model`, `effort`, `mode` and `provider` are as in `StartIntent`: the same rules fill in the agent, the mode
 * and the provider, and refuse what the caller may not use with `start_refused`. A provider saved on the computer is
 * refused too.
 */
export type AddScheduleArgs = {
  project: string;
  /** The first message of each run's session. */
  prompt: string;
  when: ScheduleTimes;
  /** Absent or blank: the prompt's first line. */
  title?: string | null;
  agent?: string | null;
  /** Absent or `default`: the agent's own at each run. */
  model?: string | null;
  /** Absent or `default`: the model's own at each run. */
  effort?: string | null;
  mode?: string | null;
  provider?: string | null;
  /** Each run in a new git worktree, where the project has a repository. Absent: yes. */
  worktree?: boolean | null;
  /** As in [`Schedule::repo`]. */
  repo?: string | null;
  /** Absent: on. */
  enabled?: boolean | null;
  /** The most runs in one day, 1 to 48. Absent: 12. */
  runsPerDay?: number | null;
  /** Run once after a time that Nexus missed because it was closed. Absent: yes. */
  catchUp?: boolean | null;
  /** Absent: `skip`. */
  overlap?: ScheduleOverlap | null;
  /** A run that still works after so many minutes is stopped, 1 to 1440. Absent or `0`: no limit. */
  timeoutMinutes?: number | null;
  idempotencyKey: string;
};

export type AddSessionCardArgs = {
  session: string;
  /** The event to add: a `voiceCall`, or the `receipt` of a purchase. */
  card: EventBody;
  idempotencyKey: string;
};

/** What the files are compared against. */
export type Against = {
  kind: "turn";
  turn: string;
} | {
  kind: "base";
} | {
  kind: "head";
} | {
  kind: "session";
} | {
  kind: "commit";
  id: string;
};

export type AgentAbility = "signIn" | "addAccount" | "deviceCode" | "signOut" | "startOn" | "switchAccounts" | "useReset" | "moveSession" | "install" | "update" | (string & {});

/** An account that an agent can run on. */
export type AgentAccount = {
  /** As in the `account` of `configureSession`. Empty: the agent's own sign-in. */
  id: string;
  state: AccountState;
  email?: string | null;
  /** The plan that it is on, for people, such as `Claude Max`. */
  plan?: string | null;
  /** New sessions start on it while it has room. */
  starts?: boolean;
  /** No session moves to it near a limit. */
  skipped?: boolean;
  limits?: PlanLimit[];
  /** When the agent's maker reported `limits`. Absent: the server does not know. */
  limitsAt?: Time | null;
  /** Resets that the person can use to clear the limits now. */
  resets?: PlanResets | null;
  /** Why the server could not read the account or its limits, for people. */
  problem?: string | null;
  /** When the sign-in ends, and the person must sign in again. */
  endsAt?: Time | null;
};

/** What the person changes of an agent. An empty `account` is the agent's own. */
export type AgentChange = {
  kind: "startOn";
  account: string;
} | {
  kind: "switchAccounts";
  on: boolean;
} | {
  kind: "skipAccount";
  account: string;
  skip: boolean;
} | {
  kind: "signOut";
  account: string;
} | {
  kind: "useReset";
  account: string;
};

/** One time that the agent typed. It says what the agent sent, not that a command ran. */
export type AgentInput = {
  text: string;
};

export type AgentInstall = {
  state: InstallState;
  version?: string | null;
  /** The shell command that installs it, as its maker gives it. Absent when it is installed. */
  command?: string | null;
  /** Why it does not answer, for people. */
  problem?: string | null;
  /** A newer version. The maker's own list of versions has it. Only with the `agentInstalls` feature. */
  update?: AgentUpdate | null;
  /** The install or update that runs, or the last one. Only with the `agentInstalls` feature. */
  run?: AgentInstallRun | null;
};

/** An install or an update of an agent: the one that runs, or the last one. */
export type AgentInstallRun = {
  id: string;
  kind: InstallKind;
  state: InstallRunState;
  /** What the installer said last, for people. Only while it runs. */
  stage?: string | null;
  /** Why it failed. */
  error?: ErrorObject | null;
};

/** An agent the person can pick, and its models. */
export type AgentModels = {
  /** The agent's id, such as `claude`. */
  agent: string;
  name: string;
  models: Model[];
};

/** One sign-in of an agent. An agent has one at a time. */
export type AgentSignIn = {
  id: string;
  /** The account that it signs in. Absent: a new one, until it is signed in. */
  account?: string | null;
  mode: SignInMode;
  state: SignInState;
  /** The page to sign in on. It is always one of the agent's maker. */
  link?: string | null;
  /** The agent opened the page itself, in the browser of the server's computer. Else the app opens `link`. */
  opened?: boolean;
  /** The code that the person types on the page, in `deviceCode` mode. */
  code?: string | null;
  /** When `code` ends. */
  codeEndsAt?: Time | null;
  /** The page can show a code that the person gives back, with `continueAgentSignIn`. */
  takesCode?: boolean;
  /** What the agent said last, for people. After `failed`: why. */
  message?: string | null;
};

/** An agent as the server has it. */
export type AgentStatus = {
  /** As in a session's `agent`. */
  agent: string;
  /** Its name, for people, such as `Claude Code`. */
  name: string;
  /** The plan that its accounts are on, for people, such as `Claude`. Absent: it runs on no plan of its own. */
  plan?: string | null;
  install: AgentInstall;
  /** The server reads the agent and its accounts now. Until it is done, the rest is what it read before. */
  checking?: boolean;
  /** When the server last read it. Absent: it did not yet, so `install` and `accounts` say nothing. */
  checkedAt?: Time | null;
  /** The agent's own account comes first. */
  accounts?: AgentAccount[];
  /** Sessions move to another account near a limit. Absent: this agent's sessions never do. */
  switchesAccounts?: boolean | null;
  /**
   * What this server can do for the agent now. Without the `agentAccounts` and
   * `agentInstalls` features it has `moveSession` at most.
   */
  can?: AgentAbility[];
  /** The sign-in that runs, or the last one that ended. */
  signIn?: AgentSignIn | null;
  /**
   * The shell command that signs it in, on the server's computer. Absent when `can` has `signIn`, and when the agent
   * is not installed.
   */
  signInCommand?: string | null;
};

/** A newer version of an installed agent. */
export type AgentUpdate = {
  version: string;
  /** The shell command that updates it the way it was installed, for the person to copy. */
  command?: string | null;
  /** Why the person runs `command` themself. Absent: `installAgent` can do it. */
  byHand?: ByHand | null;
};

/** `agentsChanged`: every agent, each time. Replace what you have. */
export type AgentsChanged = {
  agents: AgentStatus[];
};

export type AnswerSessionPromptArgs = {
  session: string;
  requestId: string;
  decision: Decision;
  /** Words for the agent, such as why the person said no. */
  message?: string | null;
  /**
   * What the person answered, when the agent asked questions. Each key is the question's `id`, or its text when it
   * has none. Each value lists the choices, or the person's own words. Every question needs an answer.
   */
  answers?: {
    [key: string]: string[];
  } | null;
  idempotencyKey: string;
};

export type AnswerSessionRequestArgs = {
  session: string;
  /** The request's `id`. Answered or closed since: `prompt_not_open`. */
  request: string;
  answer: SessionRequestAnswer;
  idempotencyKey: string;
};

export type AnswerUiRequestArgs = {
  /** The `uiRequest`'s `id`. Closed since: `prompt_not_open`. */
  request: string;
  answer?: unknown;
  /**
   * The app could not do the work. The agent reads this, so say in plain words what went wrong. `answer` then counts
   * for nothing.
   */
  error?: string | null;
};

/** One action of the shared catalog. */
export type AppAction = {
  id: string;
  title: string;
  /** A JSON Schema of its arguments. */
  args: unknown;
  tier: ActionTier;
  /** Display hints, such as a shortcut or a group. */
  hints?: {
    [key: string]: unknown;
  };
};

export type ApproveCustomAgentAnswer = {
  /** The approved agent's `id`. */
  agent: string;
};

export type ApproveCustomAgentArgs = {
  /** The `review` that the person saw. */
  review: string;
  idempotencyKey: string;
};

/** The app action that an agent wants to run. */
export type AskedAction = {
  /** The action's id, such as `session.delete`. */
  action: string;
  /** What the app asks, such as "Delete “Fix the build”?". */
  question: string;
  /** What the action does, in one line. */
  detail: string;
  /** With `schedule.enable`: the schedule that `approve` turns on. Show all of it: it is what the person agrees to. */
  schedule?: AskedSchedule | null;
};

export type AskedOverlap = "skip" | "queue" | "allow" | (string & {});

/** A schedule that an agent wants to turn on, as it would run. */
export type AskedSchedule = {
  id: string;
  title: string;
  /** The message that each run starts with. */
  prompt: string;
  agent: string;
  /** `null`: the agent's default model. */
  model?: string | null;
  mode: string;
  /** Who pays, by the id that a start takes as `provider`. */
  provider: string;
  /** Each run works in a new git worktree. */
  worktree: boolean;
  /** The repository of that worktree, in a project that holds many. */
  repo?: string | null;
  when: AskedTimes;
  /** The first run once it is on. Absent: no time starts it. */
  nextRunAt?: Time | null;
  /** That run in the time zone of the schedule, in words. */
  nextRun?: string | null;
  maxRunsPerDay: number;
  /** A run that was missed starts later. */
  catchUp: boolean;
  /** A call to its web address starts it too. */
  webhook: boolean;
  overlap: AskedOverlap;
  /** A run stops after so many minutes. Absent: no limit. */
  timeoutMinutes?: number | null;
};

/** The session that an agent wants to start. */
export type AskedStart = {
  title: string;
  /** The new session's first message. */
  prompt: string;
  agent: string;
  /** `null`: the agent's default model. */
  model?: string | null;
  /** What the new agent may do on its own, such as `plan`. */
  mode: string;
  /** Who pays, by the id that a start takes as `provider`: `nexus` or `subscription:claude:own`. */
  provider?: string | null;
  /** The name of the project that it starts in. */
  project: string;
  /** It starts in another project than the session that asks. */
  crossProject?: boolean;
  /** Where it starts when `new` names no `place`. Absent: on this computer, and the answer may name no place. */
  place?: StartPlace | null;
  /** `new` may name `cloud`. */
  cloud?: boolean;
  /** The answer may have `remember`. */
  canRemember?: boolean;
  /** The number of the pull request that the new session reviews. */
  review?: number | null;
};

/** When a schedule runs. */
export type AskedTimes = {
  kind: AskedTimesKind;
  /** With `interval`: the minutes from one run to the next. */
  minutes?: number | null;
  /** With `weekly`: the days, from 0 for Sunday to 6 for Saturday. */
  days?: number[];
  /** With `weekly`: the minute of the day. */
  minute?: number | null;
};

export type AskedTimesKind = "interval" | "weekly" | "manual" | (string & {});

/** Who the connection acts for, and when its token ends. */
export type Auth = {
  person: string;
  org?: string | null;
  /** Call `refreshAuth` before then. At expiry, Gateway closes with code 4001. */
  expiresAt?: Time | null;
};

export type AutomaticMerge = {
  method: MergeMethod;
  /** Who chose it. */
  by: string;
};

/** What a session's agent left running past its turn. */
export type Background = {
  /** The agent waits on some of it, so the session goes on by itself. False: only commands such as a dev server run. */
  waits: boolean;
  /** How many things the agent waits on, `sessions` included. 0 while `waits`: the agent did not say what. */
  waiting: number;
  /** How many commands only run. */
  running: number;
  /** The first 20: what the agent waits on, then the rest, each oldest first. */
  work: BackgroundWork[];
  /** The sessions the agent waits on. */
  sessions: string[];
};

export type BackgroundKind = "agent" | "shell" | (string & {});

/** One sub-agent or command that runs past its turn. */
export type BackgroundWork = {
  kind: BackgroundKind;
  /** The sub-agent's task, or the command. Empty: the agent did not say. */
  title: string;
  startedAt?: Time | null;
  /** Its end wakes the agent. */
  waits: boolean;
};

/** The sha256 the app read, or null for a new file. If the file differs, the answer is file_changed. */
export type BaseHash = string | null;

export type ByHand = "needsPassword" | "otherInstaller" | (string & {});

/** A number of bytes: a size, or a place in a file or in a terminal's output. */
export type Bytes = number;

/** One call. Missing `args` means `{}`. */
export type Call = {
  id: number;
  /** An operation's name, such as `sendSessionMessage`. */
  call: string;
  args?: {
    [key: string]: unknown;
  };
};

export type CancelAgentInstallArgs = {
  /** The `id` of the run. */
  run: string;
  idempotencyKey: string;
};

export type CancelSessionStartArgs = {
  /** As in the row that `createSession` answered. */
  session: string;
  idempotencyKey: string;
};

export type ChangeAgentArgs = {
  /** As in [`WatchAgentsArgs`]. */
  machine?: string | null;
  agent: string;
  change: AgentChange;
  idempotencyKey: string;
};

export type ChangeMachineArgs = {
  machine: string;
  change: MachineChange;
  idempotencyKey: string;
};

export type ChangeMcpServerArgs = {
  change: McpServerChange;
  idempotencyKey: string;
};

export type ChangeNoteArgs = {
  note: string;
  /** The version that the person saw. */
  version: string;
  change: NoteChange;
  idempotencyKey: string;
};

export type ChangePullRequestArgs = {
  session: string;
  url: string;
  change: PullRequestChange;
  idempotencyKey: string;
};

export type ChangePullRequestWatchArgs = {
  session: string;
  change: WatchChange;
  idempotencyKey: string;
};

export type ChangeQueuedMessageArgs = {
  session: string;
  /** The queued message: its `turn` from `sendSessionMessage`. */
  message: string;
  change: QueueChange;
  idempotencyKey: string;
};

export type ChangeSessionPullRequestsArgs = {
  session: string;
  change: PullRequestsChange;
  idempotencyKey: string;
};

export type ChangeSessionWorktreeArgs = {
  session: string;
  change: WorktreeChange;
  idempotencyKey: string;
};

export type ChangeStatus = "added" | "modified" | "deleted" | "renamed" | (string & {});

export type ChangeTaskAnswer = {
  /** After `background`: false when the agent did not move the command. */
  backgrounded?: boolean | null;
};

export type ChangeTaskArgs = {
  session: string;
  change: TaskChange;
  idempotencyKey: string;
};

export type ChangeTerminalArgs = {
  session: string;
  terminal: string;
  change: TerminalChange;
  idempotencyKey: string;
};

/** One changed file. A binary file counts no lines. */
export type ChangedFile = {
  path: string;
  /** A renamed file's old path. */
  from?: string | null;
  status: ChangeStatus;
  /** Lines added. */
  added: number;
  /** Lines removed. */
  removed: number;
  binary?: boolean;
};

export type CheckAgentsArgs = {
  /** As in [`WatchAgentsArgs`]. */
  machine?: string | null;
  /** Only this agent. Absent: all of them. */
  agent?: string | null;
};

export type CheckState = "pending" | "passed" | "failed" | "skipped" | (string & {});

/** A value to pick, and its name for people. */
export type Choice = {
  value: string;
  name: string;
};

/** As in [`WorktreeCleanup`]. */
export type CleanupChange = {
  merged?: boolean | null;
  archived?: boolean | null;
  /** From 1 to 365. 0: never. */
  idleDays?: number | null;
};

export type ClearNotesArgs = {
  /** Absent: every note, and the files that do not read. */
  place?: NotePlace | null;
  /**
   * How many notes the person agreed to delete. Another number than there are gets `confirmation_required`, with
   * `nexus.notes`: how many there are.
   */
  count: number;
  idempotencyKey: string;
};

/** A frame from an app to a server. */
export type ClientFrame = {
  hello: ClientHello;
} | Call;

/** The app's hello. */
export type ClientHello = {
  /** The message format the app speaks: 2. */
  protocol: number;
  /**
   * A Gateway token, or the engine's token from its token file. Never in the URL. Gateway sends none to an engine that
   * connected to it.
   */
  token?: string | null;
  /** Who the app is, for the server's logs and for consent on an engine. */
  client?: ClientInfo | null;
  /** The optional parts the app takes, including the screen work it can do for the engine. */
  features?: Feature[];
};

/** An app's name and version. */
export type ClientInfo = {
  name: string;
  version: string;
};

/**
 * A project of the person's organization, whose repositories the engine clones into one folder. The folder becomes
 * the person's own copy of the project.
 */
export type CloneCloudProjectArgs = {
  /** The project's id at Gateway. */
  cloud: string;
  /** The folder that gets the project's folder, as in [`CloneProjectArgs::into`]. */
  into?: string | null;
  idempotencyKey: string;
};

export type CloneProjectAnswer = {
  clone: ProjectClone;
};

/** A repository that the engine clones into a new folder, to add it as a project. */
export type CloneProjectArgs = {
  /** The repository's URL, or GitHub's `owner/name`. */
  source: string;
  /**
   * The folder on the engine's computer that gets the clone's own folder, as a full path. `~` stands for the
   * person's home folder. Absent: the home folder.
   */
  into?: string | null;
  idempotencyKey: string;
};

export type CloneState = "running" | "done" | "failed" | (string & {});

export type CloseTerminalArgs = {
  session: string;
  terminal: string;
  idempotencyKey: string;
};

/** A note as a cloud session gets it. Nothing in it names a folder of the person's computer. */
export type CloudNote = {
  id: string;
  /** Differs after each change of the note, as in `listNotes`. */
  version: string;
  text: string;
  name?: string | null;
  /** What the note is about. */
  description?: string | null;
  /** Never a folder. */
  place: NotePlace;
  savedBy: NoteAuthor;
  agent?: string | null;
  savedAt: Time;
};

/** The notes of the person's computer that a cloud session may read. */
export type CloudNotes = {
  /** At most 100, with at most 32 KiB of text together. */
  notes: CloudNote[];
  /** How many more notes the session would read on the person's computer. They did not fit. */
  leftOut?: number;
};

export type CodeHost = "github" | "gitlab" | (string & {});

export type Commit = {
  id: string;
  subject: string;
  author: string;
  at: Time;
};

export type CompactSessionArgs = {
  session: string;
  /** What the summary must keep. Absent: the agent decides. */
  instructions?: string | null;
  idempotencyKey: string;
};

export type ConfigureSessionArgs = {
  session: string;
  agent?: string | null;
  /** Empty: back to the agent's default. */
  model?: string | null;
  /** Empty: back to the model's default. */
  effort?: string | null;
  mode?: string | null;
  /** Send this only when the row has `fast`: elsewhere `true` is refused. */
  fast?: boolean | null;
  /**
   * The agent that the person saw when they chose another. When the session has a third one now, nothing changes.
   * This field and the ones below are only for a server with the `sessionLifecycle` feature.
   */
  expectedAgent?: string | null;
  /**
   * Who pays for the new `agent`, such as `subscription` or `nexus`. Without it, the same as before. Without `agent`, and
   * only for a server with the `ownKey` feature: who pays for this session from now on. `nexus` is the
   * organization's own key, for a session on the person's plan, until the plan resets. `planCredits` is the credits
   * that the person bought from the plan's maker, until then too. `nexusAgent` lets Nexus's own agent go on with a
   * session that waits for its plan, on Nexus credits, until then (the `nexusGoesOn` feature). `subscription` is back to the plan alone.
   */
  via?: string | null;
  /** The plan account that pays from the next turn on. Empty: the agent's own sign-in. */
  account?: string | null;
  /** Whether the agent may start sessions of its own. */
  orchestration?: boolean | null;
  idempotencyKey: string;
};

export type ContinueAgentSignInArgs = {
  /** As in [`WatchAgentsArgs`]. */
  machine?: string | null;
  signIn: string;
  step: SignInStep;
  idempotencyKey: string;
};

export type CreateSessionAnswer = {
  row: SessionRow;
  /** The start the server used. */
  start: SessionStart;
  /** The first message's turn, for `getTurn`. */
  turn: string;
};

/**
 * What the caller asks for. Leave a field out to get the default. A value that `choices` does not allow gets
 * `start_refused`, with `param` naming the field.
 */
export type CreateSessionArgs = {
  /** Absent: a session with no project, only on a server with the `noProject` feature. It has no worktree. */
  project?: string | null;
  /** The first message. It may be empty in `resolveSessionStart`, while the person still types. */
  text: string;
  /** Where to run it. */
  where?: Place | null;
  agent?: string | null;
  /** The engine also takes `default`: the agent's own model, over the one that the project or the person saved. */
  model?: string | null;
  /** The engine also takes `default`: the model's own effort. */
  effort?: string | null;
  /** What the agent may do on its own, such as `plan`. */
  mode?: string | null;
  /** The account or service that runs the model. */
  provider?: string | null;
  /**
   * The plan account that pays: an `id` from the agent's `accounts`, or as Gateway names it. It needs `agent`. Empty:
   * the agent's own sign-in. The session stays on it: the server refuses the start, or lets a turn fail, before it
   * takes another account or payer. What new sessions start on does not change. Only for a server with the
   * `planAccount` feature: another one ignores it.
   */
  planAccount?: string | null;
  /** Work in a new git worktree, not in the project's folder. */
  worktree?: boolean | null;
  /** The branch the worktree starts from. Only with a worktree. */
  base?: string | null;
  /** The name of the worktree's new branch. Only with a worktree. */
  branch?: string | null;
  /**
   * How the branch's name starts when `branch` does not name it, such as `ada/`. An engine that keeps the person's
   * own needs none.
   */
  branchPrefix?: string | null;
  /** The pull request to review: its URL. */
  review?: string | null;
  /** Attachments from `uploadAttachment`. */
  attachments?: string[];
  /**
   * Keep nothing of the session after it closes. It does not sync, reads and writes no shared memory, exports no
   * usage, and its agent keeps no history of its own. The server deletes it when it closes, and at its next start.
   * It cannot go on after its agent ends. Only for a server with the `incognito` feature: another one ignores it.
   */
  incognito?: boolean | null;
  /**
   * The `account` of the start that the person saw. When another account is signed in now, the server starts
   * nothing and answers `start_refused`, with `account` as its `param`. Absent: any account.
   */
  account?: string | null;
  /**
   * What `readNotesForCloud` of the person's own engine answered, for a cloud session. Only for a server with the
   * `startNotes` feature: another one ignores it. Notes over the limits get `invalid_request`, with `notes` as its
   * `param`, and nothing starts. They are no part of what makes a key the same start: other notes with the key of a
   * session that started get that session, which keeps its first notes.
   */
  notes?: CloudNotes | null;
  idempotencyKey: string;
};

/** An agent that the person approved. */
export type CustomAgent = {
  id: string;
  name: string;
  /** The program's file name and its arguments, on one line. */
  command: string;
  /** Why it cannot start now, for people. Absent: it can. */
  problem?: string | null;
};

export type CustomAgentFolder = "project" | (string & {});

export type Decision = "allow" | "allowSession" | "allowAlways" | "deny" | (string & {});

export type DeclineCustomAgentArgs = {
  /** The request's `id`. */
  request: string;
  idempotencyKey: string;
};

export type DeleteNotesArgs = {
  /**
   * All of them go, or none. When any changed, `note_changed` has those under `nexus.changed`, as [`Note`]s, at most
   * 200 of them. A note that is gone already counts as deleted.
   */
  notes: NoteVersion[];
  idempotencyKey: string;
};

export type DeleteSessionAnswer = {
  /** What could not be deleted from the disk, in words for the person. */
  left?: string | null;
};

export type DeleteSessionArgs = {
  session: string;
  /**
   * The person agreed to lose work that is only in the session's folder. Without it, such work answers
   * `confirmation_required`. Only for a server with the `sessionLifecycle` feature.
   */
  discardUncommitted?: boolean | null;
  idempotencyKey: string;
};

export type DeleteSessionFileArgs = {
  session: string;
  /** The file itself: never a folder or a link. */
  path: string;
  /** The hash of the file that the person looked at, as `readSessionFile` gives it. */
  baseSha256: string;
  idempotencyKey: string;
};

/**
 * Text of one item (an answer or a thinking block) before its final event, which carries the same `id`.
 *
 * No `offset`: `text` is the whole text so far, or with empty `text`, the partial text goes away.
 * `offset` n: `text` follows the first n UTF-16 units of the text so far, and anything after them drops.
 */
export type Delta = {
  id: string;
  text: string;
  /** In UTF-16 code units: the length of a JavaScript string. */
  offset?: number | null;
  /** The sub-agent's tool call the text belongs to. Absent: the main answer. */
  parent?: string | null;
  /** Whether it is an answer or the agent's thinking. Absent: the server does not say. */
  kind?: TextKind | null;
};

/** Files changed, with the lines added and removed in them. It counts only what the caller may read. */
export type DiffTotal = {
  files: number;
  added: number;
  removed: number;
};

export type DirectoryReach = "direct" | "held" | (string & {});

/** One session elsewhere. */
export type DirectorySession = {
  /** The session's id. An agent messages the session by this id. */
  id: string;
  kind: DirectorySessionKind;
  title: string;
  /** The session's status, as its own server says it, such as `idle` or `running`. */
  status?: string | null;
  /** The name of the session's project on its own computer. */
  projectName?: string | null;
  /** The id of the computer the session runs on. */
  computerId?: string | null;
  /** Its computer is online now. */
  online?: boolean;
  reach: DirectoryReach;
};

export type DirectorySessionKind = "local" | "cloud" | "botRun" | (string & {});

export type DirectoryUnavailable = "signedOut" | "meshOff" | (string & {});

export type DraftKind = "commit" | "pullRequest" | (string & {});

/** Words for the person to read and change. Nothing is committed or opened. */
export type DraftSessionTextAnswer = {
  /** The whole message of a commit, or the title of a pull request. */
  title: string;
  /** The description of a pull request, in Markdown. */
  body?: string;
};

export type DraftSessionTextArgs = {
  session: string;
  /**
   * `commit` is a commit of every change, or of `files`. `pullRequest` is the pull request of the session's own
   * branch, with what is not committed yet, or only `files` of it.
   */
  kind: DraftKind;
  /** For a commit: a repository inside the session's folder, by its path in `repositories` of `getSessionGit`. */
  repo?: string | null;
  /**
   * For a commit of only these files, as in the `commit` action, or a pull request that commits only them. Only for
   * a server with the `commitFiles` feature.
   */
  files?: string[] | null;
};

/** No fields: `{}`. */
export type Empty = Record<string, unknown>;

export type Encoding = "utf8" | "base64" | (string & {});

/** The settings as they apply now: a setting that the person never changed has its default. */
export type EngineSettings = {
  subsessions: SubsessionSettings;
  worktrees: WorktreeSettings;
  hooks: HookSettings;
  /**
   * The person lets the apps on this computer show conversations from other coding tools. An organization can lock
   * this: the app that shows them applies the lock.
   */
  localHistory: boolean;
};

/** `engineUpdateChanged`: all that an update waits for now. Replace what you have. Empty: nothing holds an update. */
export type EngineUpdateChanged = {
  waitsFor: UpdateHold[];
};

export type EntryKind = "file" | "folder" | "link" | (string & {});

/** One error, as both servers and the REST API send it. */
export type ErrorObject = {
  /** The class of the error. Handle an unknown `code` by it. */
  type: ErrorType;
  /** Stable. The codes this protocol uses are in [`CODES`]. */
  code: string;
  /** For people. It can change at any time. */
  message: string;
  /** The argument at fault, when there is one. */
  param?: string | null;
  /** Details, when the error has any, such as `retryAfterMs`. */
  nexus?: {
    [key: string]: unknown;
  } | null;
};

export type ErrorType = "invalid_request_error" | "authentication_error" | "permission_error" | "not_found" | "rate_limit_error" | "billing_error" | "server_error" | (string & {});

/** An event's content. `kind` names it. The kinds are the session event types of nexus-session-types, plus `omitted` with its `bytes` and `reason`. Read an unknown kind as an unreadable event. */
export type EventBody = {
  kind: string;
  [key: string]: unknown;
};

export type ExportNotesArgs = {
  to: NoteExport;
  idempotencyKey: string;
};

export type Feature = "sessions" | "account" | "actions" | "browser" | "video" | "secret" | "window" | "consent" | "workspace" | "terminals" | "chatSettings" | "fullWorkspace" | "sharedCommands" | "commandHistory" | "sessionLifecycle" | "relatedSessions" | "sessionCards" | "workspaceExtras" | "sessionRequests" | "agentWork" | "sessionDetails" | "projectSettings" | "projectFiles" | "cloudProjects" | "cloudClones" | "folders" | "schedules" | "nestedSessions" | "projects" | "noProject" | "pullRequests" | "pullRequestWatch" | "deleteFile" | "machines" | "gitSetup" | "terminalList" | "commitFiles" | "engineSettings" | "mcpServers" | "mergeBack" | "cancelStart" | "agents" | "agentAccounts" | "customAgents" | "agentInstalls" | "planAccount" | "planAttachments" | "ownKey" | "nexusGoesOn" | "rewindFiles" | "messageDelivery" | "sharedMemory" | "startNotes" | "keepSignIn" | "freshStore" | "fixedGateway" | "ownWorktrees" | "queueHeldBy" | "signOutStopsAgents" | "engineUpdate" | "sessionsByPerson" | "schedulesByPerson" | "sessionDirectory" | "signIn" | "incognito" | (string & {});

/** One changed file with its hunks. */
export type FileDiff = {
  file: ChangedFile;
  /** Empty for a binary file, and with `tooLarge`. */
  hunks: Hunk[];
  /** Its changes alone are over `limits.diffBytes`. */
  tooLarge?: boolean;
};

/** One entry of a folder. */
export type FileEntry = {
  name: string;
  /** Relative to the session's folder. */
  path: string;
  kind: EntryKind;
  /** A file's size. A `recursive` list gives none. */
  size?: Bytes | null;
  /** Git ignores it. Only the owner gets such entries. */
  ignored?: boolean;
};

/** One match: a file, or a line of one. */
export type FileMatch = {
  path: string;
  /** The line's number, from 1, in a search by text. */
  line?: number | null;
  /** The line, in a search by text. A server may shorten a long one. */
  text?: string | null;
  /** Where the line's first match starts in the whole line, from 1, in UTF-16 units: an editor's column. */
  column?: number | null;
  /** Where that match is in `text`. */
  mark?: TextRange | null;
  /** Git ignores the file. Only the owner gets such matches. */
  ignored?: boolean;
};

export type FinishSessionAnswer = {
  /** What the merge did. After `merge` and `keep`. */
  merge?: SessionMerge | null;
  /** The sessions that went to the archive. */
  discarded?: string[];
  /** The session is gone. After `close`. */
  deleted?: boolean;
};

export type FinishSessionArgs = {
  session: string;
  how: SessionFinish;
  idempotencyKey: string;
};

/**
 * The message that a session starts with, until the session has its first event. Whoever may read the session may read
 * it. Its files come by name only.
 */
export type FirstMessage = {
  /** The id its turn has, or will have. */
  turn: string;
  text: string;
  /** The files that go with it, in the person's order. */
  files?: FirstMessageFile[];
};

export type FirstMessageFile = {
  name: string;
  kind: FirstMessageFileKind;
};

export type FirstMessageFileKind = "image" | "file" | (string & {});

export type Folder = {
  name: string;
  /** As in [`ListFoldersAnswer::branch`]. A short commit when it is on no branch. */
  branch?: string | null;
  project?: string | null;
};

export type GetNoteArgs = {
  note: string;
};

/**
 * The project whose commands an app reads: `project`, or the one of `session`. A call names one of the two. Gateway
 * takes a session only, because each computer keeps its own commands.
 */
export type GetProjectCommandsArgs = {
  project?: string | null;
  session?: string | null;
};

export type GetProjectSettingsArgs = {
  project: string;
};

export type GetPullRequestArgs = {
  session: string;
  /** One that is linked to the session. Absent: its latest. */
  url?: string | null;
};

export type GetScheduleAnswer = {
  schedule: Schedule;
  prompt: string;
};

export type GetScheduleArgs = {
  schedule: string;
};

export type GetSessionAnswer = {
  row: SessionRow;
  prompts: OpenPrompt[];
  turn?: Turn | null;
  /** What the agent asks the person for beside its prompts, as in `sessionLive`. Absent: the server does not say. */
  requests?: SessionRequest[] | null;
  /** What the agent changed in the app that can still be undone, as in `sessionLive`. */
  actions?: SessionAction[] | null;
  /** The message that the session starts with, while it has no event, as in `sessionLive`. */
  firstMessage?: FirstMessage | null;
};

export type GetSessionChangesAnswer = {
  /** By path. */
  files: ChangedFile[];
  /** Over every page. */
  total: DiffTotal;
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type GetSessionChangesArgs = {
  session: string;
  against: Against;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most `limits.changedFiles`. */
  limit?: number | null;
  /**
   * A repository inside the session's folder, by its path in `repositories` of `getSessionGit`. Every path in the
   * answer stays relative to the session's folder.
   */
  repo?: string | null;
};

export type GetSessionConnectionAnswer = {
  /** What the agent's process reports now, as in the `connection` event: its model, who pays, its account, MCP servers, skills and plugins. */
  connection: {
    [key: string]: unknown;
  };
};

/** One file's changes. Over `limits.diffBytes`, the call gets `diff_too_large`, with `added` and `removed` in `nexus`. */
export type GetSessionDiffAnswer = {
  /** The file's line counts. `null` when nothing changed. */
  file?: ChangedFile | null;
  /** Empty for a binary file. */
  hunks: Hunk[];
};

export type GetSessionDiffArgs = {
  session: string;
  path: string;
  against: Against;
  /** As in `getSessionChanges`. `path` stays relative to the session's folder. */
  repo?: string | null;
};

export type GetSessionGitArgs = {
  session: string;
  /** A repository inside the session's folder, by its path in `repositories`. */
  repo?: string | null;
};

export type GetTurnArgs = {
  session: string;
  turn: string;
  /**
   * Where the page of `result.text` starts, in UTF-16 units: the last answer's `nextOffset`. Absent: 0.
   * Past the text's end, or inside a character: `invalid_request`.
   */
  offset?: number | null;
  /** Answer when the turn ends or this time passes, up to `limits.turnWaitMs`. Absent: answer now. */
  waitMs?: number | null;
};

/** What git should do. */
export type GitAction = {
  kind: "commit";
  message: string;
  /**
   * Paths in the folder that the action runs in, as `getSessionChanges` gives them, at least one. Each goes in
   * whole, also a new, deleted or renamed one (either path names it), and what is staged of other files stays
   * staged. A path outside the folder or with no change gets `git_failed`, which names it in `nexus.output`.
   *
   * Only for a server with the `commitFiles` feature. Another one ignores it and commits every change.
   */
  files?: string[] | null;
} | {
  kind: "fetch";
} | {
  kind: "pull";
  /**
   * Puts the branch's own commits on top of the upstream's. On a conflict nothing changes: `git_failed`, with
   * the files in `nexus.conflicts`. Only for a server with the `fullWorkspace` feature.
   */
  rebase?: boolean;
} | {
  kind: "push";
} | {
  kind: "init";
} | {
  kind: "createBranch";
  name: string;
} | {
  kind: "switchBranch";
  name: string;
};

/** Whose name a commit in the session's folder has. Both absent: git knows no name, and refuses to commit. */
export type GitIdentity = {
  name?: string | null;
  email?: string | null;
};

/**
 * A remote of a repository, such as `origin` at `owner/name` on `github.com`. It never has the URL, which can hold a
 * password.
 */
export type GitRemote = {
  name: string;
  /** Absent, as `repository`, for a remote that is a folder or has another kind of URL. */
  host?: string | null;
  repository?: string | null;
};

/** The session that handed its work to another one, as it was then. */
export type HandoffFrom = {
  session: string;
  title: string;
  agent: string;
};

export type HeldBy = "person" | "engine" | (string & {});

export type Hook = {
  /** It changes with the hook's event or command. */
  id: string;
  event: HookEvent;
  /** A shell command. It runs as the person. */
  command: string;
  /** The engine ends a command that runs longer. */
  timeoutSecs: number;
};

/** A change of one hook. The other hooks stay. */
export type HookChange = {
  kind: "add";
  event: HookEvent;
  command: string;
  /** From 1 to 600. Absent: the default. */
  timeoutSecs?: number | null;
} | {
  kind: "replace";
  hook: string;
  event: HookEvent;
  command: string;
  /** From 1 to 600. Absent: the default. */
  timeoutSecs?: number | null;
} | {
  kind: "remove";
  hook: string;
};

export type HookEvent = "turnFinished" | "needsYou" | "settled" | "snoozed" | "archived" | "checkFailed" | (string & {});

/** The commands that run on this computer when something happens in a session. */
export type HookSettings = {
  hooks: Hook[];
  /** The organization turned hooks off: none runs, and no app can change them. */
  locked: boolean;
};

/** One run of changed lines, with the lines around it. Line numbers start at 1. */
export type Hunk = {
  oldStart: number;
  oldLines: number;
  newStart: number;
  newLines: number;
  /** The line above that git names for it, such as its function's. A server may leave it out. */
  heading?: string | null;
  /**
   * Each line as git writes it: a space, `+` or `-`, then the text. `\ No newline at end of file` follows a last
   * line with no line break.
   */
  lines: string[];
};

export type ImportNotesArgs = {
  /** `claude` or `codex`. */
  agent: string;
  /** Its memory of the repository that this folder is in. Absent: its memory for all projects. */
  folder?: string | null;
  idempotencyKey: string;
};

export type InstallAgentAnswer = {
  run: AgentInstallRun;
};

export type InstallAgentArgs = {
  /** As in a session's `agent`. */
  agent: string;
  idempotencyKey: string;
};

export type InstallKind = "install" | "update" | (string & {});

export type InstallRunState = "running" | "done" | "failed" | "cancelled" | (string & {});

export type InstallState = "installed" | "missing" | "unknown" | (string & {});

/** `lagged`: the server ended this subscription because the app fell behind. Watch again from `after`. */
export type Lagged = {
  /** The session, for a subscription to one session. */
  session?: string | null;
  /** The last `seq` that reached the app on this `watchSession` subscription. A list watches again from the start. */
  after?: Seq | null;
  /** The terminal, for a `watchTerminal` subscription. Watch it again from the app's own cursor. */
  terminal?: string | null;
};

/** How a session's latest turn ended. */
export type LastTurn = {
  /** `done`, `failed` or `interrupted`. */
  state: TurnState;
  /** Why a failed turn failed, in words for a person. Absent: the agent did not say. */
  error?: string | null;
};

export type LeftToTheOther = {
  session: string;
  what: OtherAppsPart;
  /** Why, in words for a log. */
  reason: string;
};

/** A turn that the person's plan stopped at its usage limit. */
export type Limited = {
  /** When the limit resets. Absent: the agent did not say. */
  resetsAt?: Time | null;
  /** The session goes on by itself at `resetsAt`. `updateSession` changes it with `continueAtReset`. */
  scheduled: boolean;
  /**
   * The plan's maker would take the next call from the person's paid credits. So messages wait for the reset, until
   * the person picks the credits: `configureSession` with `via` `planCredits`.
   */
  credits?: boolean;
};

/** The limits and timings the server applies to this connection. Each server picks its own values. */
export type Limits = {
  /** A larger frame closes the connection with code 1009. */
  frameBytes: number;
  /** The server sends a WebSocket ping this often. */
  pingIntervalMs: number;
  /** The server closes a connection that reads nothing, or answers no ping, for this long. */
  quietTimeoutMs: number;
  /** The first reconnect waits a random time up to this. Each later wait may be twice as long. */
  reconnectBaseMs: number;
  /** No reconnect waits longer than this. A connection that stays up this long starts the waits over. */
  reconnectMaxMs: number;
  /** More calls in a minute get `rate_limited`. */
  callsPerMinute?: number | null;
  /** More subscriptions on the connection get `subscription_limit`. */
  subscriptions?: number | null;
  /** The longest `waitMs` that `getTurn` honours. */
  turnWaitMs?: number | null;
  /** The most UTF-16 units of `result.text` in one `getTurn` answer. */
  turnTextUnits?: number | null;
  /** The most tools in one `listSessionTools` page. */
  tools?: number | null;
  /** The most bytes of a file in one `readSessionFile` or `writeSessionFile`. */
  fileBytes?: number | null;
  /** A larger diff gets `diff_too_large`. */
  diffBytes?: number | null;
  /** The most entries in one `listSessionFiles` page. */
  folderEntries?: number | null;
  /** The most matches in one `searchSessionFiles` page. */
  searchMatches?: number | null;
  /** The most files in one page of a session's changes. */
  changedFiles?: number | null;
  /** More open terminals in a session get `terminal_limit`. */
  terminals?: number | null;
  /** The most bytes in one `terminalOutput`. */
  terminalOutputBytes?: number | null;
  /** The most bytes in one `writeTerminal`. */
  terminalWriteBytes?: number | null;
  /** The bytes of output the server keeps for each terminal. A watch cannot start before them. */
  terminalKeptBytes?: number | null;
};

export type LinkedPullRequest = {
  url: string;
};

/** The last inputs, the oldest first. What the person types is never in it. */
export type ListAgentInputsAnswer = {
  inputs: AgentInput[];
  /** The agent typed more before these. */
  truncated?: boolean;
};

export type ListAgentInputsArgs = {
  session: string;
  terminal: string;
};

export type ListAppActionsAnswer = {
  actions: AppAction[];
};

/** The approved agents of the person who is signed in. */
export type ListCustomAgentsAnswer = {
  agents: CustomAgent[];
};

export type ListFoldersAnswer = {
  /** The folder's full path. */
  path: string;
  /** Its git branch, when it is a repository. */
  branch?: string | null;
  /** The id of the project it is already. */
  project?: string | null;
  /** The folders in it by name, hidden ones last. */
  folders: Folder[];
  /** There are more folders than the engine lists. */
  truncated?: boolean;
};

export type ListFoldersArgs = {
  /** A full path. `~` stands for the person's home folder, and so does an empty path. */
  path: string;
};

export type ListModelsAnswer = {
  agents: AgentModels[];
};

export type ListNoteRepositoriesAnswer = {
  repositories: NoteRepository[];
};

export type ListNotesAnswer = {
  /** The newest come first. */
  notes: Note[];
  /** How many notes there are on all pages. */
  total: number;
  next?: string | null;
};

export type ListNotesArgs = {
  /** Only the notes that have each of these words in their text, name or description, whatever the case. */
  query?: string | null;
  /** Absent: every place. */
  place?: NotePlace | null;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** The most notes in the page. The server can send fewer. */
  limit?: number | null;
};

export type ListOrgsAnswer = {
  orgs: Org[];
};

export type ListProjectsAnswer = {
  projects: Project[];
};

export type ListProjectsArgs = {
  /** Only this organization's projects. */
  org?: string | null;
  /**
   * `true`: only archived projects. Absent: only projects not archived. Only for a server with the `projects`
   * feature.
   */
  archived?: boolean;
};

export type ListSchedulesAnswer = {
  /** The oldest first. */
  schedules: Schedule[];
  /**
   * The server has a sign-in and does not know yet whose it is, so schedules of that person can be missing. Only from a
   * server with the `schedulesByPerson` feature.
   */
  personUnknown?: boolean;
};

/** The changed files with their hunks. `getSessionChanges` gives the totals. */
export type ListSessionDiffsAnswer = {
  /** By path. */
  diffs: FileDiff[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type ListSessionDiffsArgs = {
  session: string;
  against: Against;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** The most files, at most `limits.changedFiles`. A page ends earlier when its lines reach `limits.diffBytes`. */
  limit?: number | null;
  /** As in `getSessionChanges`. */
  repo?: string | null;
};

export type ListSessionEventsAnswer = {
  events: StoredEvent[];
  /** The session's last stored `seq`. */
  head: Seq;
};

export type ListSessionEventsArgs = {
  session: string;
  /** The last `seq` the app has, or 0 for none. */
  after?: Seq;
  /** At most 100 events, and at most 512 KiB. */
  limit?: number | null;
};

export type ListSessionFilesAnswer = {
  /** By name, or by path in a `recursive` list. The entries inside a folder need their own call. */
  entries: FileEntry[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type ListSessionFilesArgs = {
  session: string;
  /** The folder. Absent or empty: the session's own folder. */
  path?: string;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most `limits.folderEntries`. */
  limit?: number | null;
  /**
   * Every file below the folder in one list, and no folder. Only a folder the list does not go into is an entry of
   * its own: one that git ignores, or another repository. Only for a server with the `fullWorkspace` feature.
   */
  recursive?: boolean;
};

export type ListSessionToolsAnswer = {
  tools: SessionTool[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type ListSessionToolsArgs = {
  session: string;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most `limits.tools`. */
  limit?: number | null;
};

export type ListSessionsAnswer = {
  rows: SessionRow[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
  /**
   * The server has a sign-in and does not know yet whose it is, so sessions of that person can be missing. Only from a
   * server with the `sessionsByPerson` feature.
   */
  personUnknown?: boolean;
};

/** Which rows a list or a watch covers. Every filter is optional. */
export type ListSessionsArgs = {
  project?: string | null;
  /** Only rows in these states. */
  state?: SessionState[];
  /** `true`: only archived rows. `false`: only rows not archived. Absent: both. */
  archived?: boolean | null;
  /** Each row has its `details`. Only for a server with the `sessionDetails` feature, or in a list with `within`. */
  details?: boolean;
  /**
   * Only this session and every one below it, each with its `parent`. Only for a server with the `nestedSessions`
   * feature.
   */
  within?: string | null;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most 200. */
  limit?: number | null;
};

/**
 * The first page has every open terminal, and the shared commands that ended last. Each later page has the commands
 * that ended and are older. A page starts with its oldest.
 */
export type ListTerminalsAnswer = {
  terminals: Terminal[];
  /** The cursor of the next page. Absent on the last page, and from a server without the `commandHistory` feature. */
  next?: string | null;
};

export type ListTerminalsArgs = {
  session: string;
  /** The `next` of the page before. Only for a server with the `commandHistory` feature. */
  cursor?: string | null;
  /** The most shared commands that ended, at most 200. Only for a server with the `commandHistory` feature. */
  limit?: number | null;
};

/** Where people put a session in their lists. It belongs to the session, so every person and device sees the same. */
export type Listing = {
  /** Held at the top of its project. */
  pinned: boolean;
  /** Done with: out of the active list, and at rest. A person's message or a new turn brings it back. */
  settled: boolean;
  /** Out of the active list until this time. A time in the past is awake. */
  snoozedUntil?: Time | null;
};

/** A machine that sessions run on. A field that is absent does not apply, or the server does not know it. */
export type Machine = {
  /** As in a session's `where.machine`. */
  id: string;
  name: string;
  /** `cloud`, or `server` for one that the person brought. */
  kind: PlaceKind;
  state: MachineState;
  /** Nexus on the machine is connected to the server now. */
  online: boolean;
  /**
   * The features of the server's hello that work for the sessions on it. A machine with an older Nexus can lack some.
   * Absent: not known, so go by the hello.
   */
  features?: Feature[] | null;
  /** The session it was made for. Absent for a server. */
  session?: string | null;
  /** A bot uses it. Show it as the bot's: the person sends it nothing. */
  bot?: boolean;
  /** When a machine that waits for a place stops waiting. While `queued`. */
  queuedUntil?: Time | null;
  /** When it goes to sleep if nothing more happens. Absent while something keeps it awake with no end. */
  sleepAt?: Time | null;
  sleepingSince?: Time | null;
  /** Why it sleeps. Absent when the person put it to sleep. */
  sleepReason?: SleepReason | null;
  /** When its next scheduled run is due. It wakes for that by itself. */
  nextRunAt?: Time | null;
  /** What keeps it awake, as it last said. While it sleeps: what still ran, but did not count, when it went to sleep. */
  work?: MachineWork[];
  /** The person asked to keep it awake. It is not in `work`. */
  hold?: MachineHold | null;
  /** The steps of its session's start so far, in order. At most the last one runs. */
  start?: StartStep[];
  /** Why it did not start or wake, or why its session did not start. */
  failure?: MachineFailure | null;
};

export type MachineAnswer = {
  machine: Machine;
};

/** What to do with a machine. */
export type MachineChange = {
  kind: "wake";
} | {
  kind: "sleep";
} | {
  kind: "hold";
  /** From now. Absent: until the session is archived. */
  minutes?: number | null;
} | {
  kind: "release";
};

/** Why a machine or its session did not start. */
export type MachineFailure = {
  /** The reason, for people. */
  message: string;
  /** The same for a program, such as `out_of_capacity`. Show `message` for a code that you do not know. */
  code?: string | null;
  /** The step of the start that failed. */
  step?: StartStepKind | null;
  /** Whether the same again can work with nothing changed. Absent: the server does not know. */
  retry?: boolean | null;
};

/** Until when the person keeps a machine awake. */
export type MachineHold = {
  /** Absent: until the session is archived. */
  until?: Time | null;
};

export type MachineState = "queued" | "starting" | "ready" | "stopping" | "sleeping" | "failed" | (string & {});

/** One thing that runs on a machine. */
export type MachineWork = {
  kind: MachineWorkKind;
  /** What it is, for people, such as the command. */
  label: string;
  /** Why it does not keep the machine awake. Absent: it does. */
  ignored?: WorkIgnored | null;
};

export type MachineWorkKind = "turn" | "question" | "command" | "preview" | "browser" | "mcp" | "subagent" | "agentRequest" | (string & {});

/** `machinesChanged`: the person's machines, in the same way as `sessionsChanged`. */
export type MachinesChanged = {
  reset?: boolean;
  more?: boolean;
  rows?: Machine[];
  /** The ids of the machines that are gone. */
  removed?: string[];
};

export type McpProblem = "name" | "plugin" | (string & {});

export type McpRun = {
  kind: "command";
  command: string;
  args?: string[];
} | {
  kind: "url";
  url: string;
};

/** An environment variable of a command, or a header of a URL. No answer has its value. */
export type McpSecret = {
  name: string;
  /** A value is saved. Without one the server starts, and this variable or header is missing. */
  saved: boolean;
};

export type McpSecretInput = {
  name: string;
  /** It goes to the computer's credential store. Absent or empty: the saved one stays. */
  value?: string | null;
};

export type McpServer = {
  /** Its id too: no other server has it, in any case. */
  name: string;
  /** The person's switch. An agent starts without the servers that are off. */
  on: boolean;
  runs: McpRun;
  secrets: McpSecret[];
  /** Agents do not get this server, whatever `on` says. Absent: nothing is wrong. */
  problem?: McpProblem | null;
};

/** A change of one server, by its name. The other servers stay. */
export type McpServerChange = {
  kind: "add";
  server: McpServerInput;
} | {
  kind: "replace";
  name: string;
  server: McpServerInput;
} | {
  kind: "turn";
  name: string;
  on: boolean;
} | {
  kind: "remove";
  name: string;
};

export type McpServerInput = {
  /** From 1 to 64 letters, digits, `-` and `_`. */
  name: string;
  runs: McpRun;
  /** All of them: a secret that is not here goes, with its value. */
  secrets?: McpSecretInput[];
};

export type McpServers = {
  servers: McpServer[];
};

export type MergeHow = "now" | "automatic" | "queue" | (string & {});

export type MergeMethod = "merge" | "squash" | "rebase" | (string & {});

/** What a merge does now, or why there is none. */
export type MergeOffer = {
  /** What `mergePullRequest` takes as `how`. Absent: nothing can merge now. */
  how?: MergeHow | null;
  /**
   * Why nothing can merge, in sentences for the person. Empty also for one that is merged or closed, waits in the
   * queue, or merges by itself.
   */
  blocked: string[];
  /** The methods the repository allows. */
  methods: MergeMethod[];
  /** The one to offer first. */
  method?: MergeMethod | null;
  /** Somebody chose that it merges by itself once its checks pass. */
  automatic?: AutomaticMerge | null;
  /** It waits in the base branch's merge queue. */
  queued?: boolean;
  /** Its place in that queue, from 1. */
  position?: number | null;
};

/** A merge, as the person saw and confirmed it. Any difference by now refuses it. */
export type MergePullRequestArgs = {
  session: string;
  url: string;
  /** The `head` of the page that the person saw. */
  head: string;
  how: MergeHow;
  method: MergeMethod;
  idempotencyKey: string;
};

export type MessageDelivery = "steer" | "wait" | (string & {});

/** One model of an agent. */
export type Model = {
  id: string;
  name: string;
  /** The agent's default model. */
  default?: boolean;
};

/** Gives every note of a repository to the one that `folder` is in, such as after the person moved the repository. */
export type MoveNotesArgs = {
  repository: string;
  folder: string;
  idempotencyKey: string;
};

/** A webhook with its token. Only this answer has the token, so show it to the person now. */
export type NewScheduleWebhook = {
  url: string;
  token: string;
};

/** One new thing on a pull request. */
export type NewsItem = {
  kind: "checkFailed";
  name: string;
  url?: string | null;
} | {
  kind: "checksPassed";
} | {
  kind: "reviewed";
  author: string;
  state: ReviewState;
  body: string;
} | {
  kind: "commented";
  author: string;
  body: string;
} | {
  kind: "conflicts";
} | {
  kind: "merged";
} | {
  kind: "closed";
};

/** A note, without its whole text: `getNote` has that. */
export type Note = {
  id: string;
  /** Differs after each change of the note. Send it with yours. */
  version: string;
  /** The start of its first line. */
  preview: string;
  /** Absent: it has no name of its own. */
  name?: string | null;
  place: NotePlace;
  /** The name of a repository's place, for people, such as `owner/repo`. */
  placeName?: string | null;
  savedBy: NoteAuthor;
  /** The agent that saved it, or that it was imported from. */
  agent?: string | null;
  /** An edit does not change it. */
  savedAt: Time;
};

/** A note and its text. The error `note_changed` has it too, under `nexus.current`. */
export type NoteAnswer = {
  note: Note;
  text: string;
  /** The text is too long for one answer, and this is its start. The server takes no edit of this note. */
  cut?: boolean;
};

export type NoteAuthor = "person" | "agent" | "import" | (string & {});

export type NoteChange = {
  kind: "edit";
  text: string;
} | {
  kind: "move";
  place: NotePlace;
} | {
  kind: "copy";
  place: NotePlace;
};

/** How many notes the call moved, imported or exported. */
export type NoteCount = {
  notes: number;
};

export type NoteExport = {
  kind: "agent";
  agent: string;
  folder?: string | null;
} | {
  kind: "file";
  path: string;
  /** Absent: every place. */
  place?: NotePlace | null;
};

/** Where a note counts. */
export type NotePlace = {
  kind: "everywhere";
} | {
  kind: "repository";
  repository: string;
} | {
  kind: "folder";
  folder: string;
};

/** A repository that has notes, or that a project of the computer is in. */
export type NoteRepository = {
  /** As in [`NotePlace::Repository`]. */
  repository: string;
  /** For people, such as `owner/repo`. */
  name: string;
  notes: number;
  /** The repository is not on the computer any more, so no agent reads its notes. `moveNotes` gives them to another. */
  gone?: boolean;
  /** The folders of the projects in it. */
  folders?: string[];
};

/** The note that a change made, and its version now. */
export type NoteSaved = {
  note: string;
  version: string;
};

/** A note as the person saw it. */
export type NoteVersion = {
  note: string;
  version: string;
};

/**
 * A prompt that waits on a person. It opened with an `approval` event that carries the same `requestId`.
 * A `ui` prompt waits for an app that offers its `feature`. That app answers with `answerUiRequest`, or says no here
 * with `deny`, the one option.
 * A `signIn` prompt opened with a `notice` event whose `noticeKind` is `signInWait`. It takes no answer and has no
 * options: it closes when the `agent` is signed in, or when the person stops the session.
 */
export type OpenPrompt = {
  requestId: string;
  kind: PromptKind;
  /** One line for a person, such as "Run `npm test`". */
  summary: string;
  /** The decisions the agent accepts. */
  options: PromptOption[];
  /**
   * A `ui` prompt names the app feature that handles it.
   * An approval can require a full review before the person allows it.
   */
  feature?: Feature | null;
  /** What a `question` prompt asks, in order. Any other prompt has none. */
  questions?: PromptQuestion[];
  /** The agent that a `signIn` prompt waits for, such as `codex`. Any other prompt has none. */
  agent?: string | null;
};

export type OpenSessionPullRequestAnswer = {
  url: string;
  /** Absent when the URL holds none. */
  number?: number | null;
};

/**
 * Commits every change, or `files`, with `title`, pushes the branch, and opens its pull request. One that is open already gets the
 * new commits, and keeps its title and text.
 */
export type OpenSessionPullRequestArgs = {
  session: string;
  title: string;
  /** Markdown. */
  body?: string;
  /** A line the person chose to put below every description. */
  footer?: PullRequestFooter | null;
  /**
   * Commit only these, as in the `commit` action, before the push. An empty list commits nothing: only what is
   * committed already goes out. Only for a server with the `commitFiles` feature.
   */
  files?: string[] | null;
  idempotencyKey: string;
};

export type OpenTerminalArgs = {
  session: string;
  cols: number;
  rows: number;
  /**
   * Runs this one command in the person's login shell, and ends with it. Absent: a shell. Only for a server with the
   * `sharedCommands` feature.
   */
  command?: string | null;
  /** The agent can read it: it is of kind `command`. Only for a server with the `sharedCommands` feature. */
  shared?: boolean;
  idempotencyKey: string;
};

/** An organization. */
export type Org = {
  id: string;
  name: string;
  /** Its handle in addresses, when it has one. */
  handle?: string | null;
};

export type OtherAppsPart = "folder" | "savedPoints" | (string & {});

export type OwnSessionWorktreesAnswer = {
  /** The sessions whose worktree is their own now, also the ones where it was before. */
  owned: string[];
  /** What stays the other app's. A session can be here for its saved points, and in `owned` for its folder. */
  left: LeftToTheOther[];
};

export type OwnSessionWorktreesArgs = {
  /**
   * The whole path of the data folder of the app that made the folders. That app must not run, nor its background
   * service.
   */
  otherData: string;
  sessions: SessionToOwn[];
  idempotencyKey: string;
};

/** The person a connection acts for. */
export type Person = {
  id: string;
  name?: string | null;
  email?: string | null;
};

export type PingAnswer = {
  now: Time;
};

/** Where a session runs. */
export type Place = {
  kind: PlaceKind;
  /** The machine, for a cloud or server session, or the computer, for a local session that Gateway serves. */
  machine?: string | null;
  /** The computer's name, for people. Only on a local session that Gateway serves. */
  name?: string | null;
  /**
   * Whether the computer is connected to Gateway now. False: the rest of the row is what Gateway last stored.
   * Only on a local session that Gateway serves.
   */
  online?: boolean | null;
};

/** A place to pick, and its name for people. */
export type PlaceChoice = {
  value: Place;
  name: string;
};

export type PlaceKind = "cloud" | "local" | "server" | (string & {});

/** One limit of a plan. */
export type PlanLimit = {
  /** For people, such as `Weekly`. */
  label: string;
  /** The models that it covers. Empty: the whole plan. */
  models?: string[];
  /** From 0 to 100. */
  usedPercent: number;
  resetsAt?: Time | null;
};

export type PlanResets = {
  available: number;
  /** When the first one expires. */
  expiresAt?: Time | null;
};

/** A project. On an engine, a local project is a folder. A server with the `projects` feature sends the optional facts. */
export type Project = {
  id: string;
  name: string;
  org?: string | null;
  /** Its folder is in a git repository. Absent: the server does not say. */
  git?: boolean | null;
  /**
   * The repositories it holds, the main one first, as `github.com/acme/web`: the host in lower case, with no scheme,
   * no credentials and no `.git`. A remote that is a folder is left out.
   */
  repositories?: string[];
  /** Held at the top of the list. */
  pinned?: boolean;
  /** Out of the list. Its sessions and files stay. */
  archived?: boolean;
  /**
   * The id of the organization's project that this folder is the person's own copy of. An engine with the
   * `cloudProjects` feature sends it, for the organization the person is signed in to.
   */
  cloud?: string | null;
};

export type ProjectAnswer = {
  project: Project;
};

/** Where a clone stands. */
export type ProjectClone = {
  id: string;
  /** The repository as `cloneProject` named it, with no credentials. The project's name for `cloneCloudProject`. */
  source: string;
  state: CloneState;
  /** What git does now, such as `Receiving objects`. Only while it runs. */
  stage?: string | null;
  /** How far that stage is, from 0 to 100. Absent: git does not say. */
  percent?: number | null;
  /** The id of the project it became. */
  project?: string | null;
  /** Why it failed. */
  error?: ErrorObject | null;
  /** The organization's project that `cloneCloudProject` named. */
  cloud?: string | null;
  /** Each repository of that project, in the project's order. */
  repositories?: RepositoryClone[];
  /** Why the setup of that project's folder failed. The project is there all the same. */
  setupError?: ErrorObject | null;
};

/** A named shell command that a person starts in a session's terminal. The server only keeps it. */
export type ProjectCommand = {
  /** The app's own, and the same after a rename. No two commands of a project share an id, a name or a shortcut. */
  id: string;
  name: string;
  command: string;
  /** The key that starts it, such as `Mod+Alt+Shift+KeyR`. */
  shortcut?: string | null;
};

/** The commands as the server keeps them, with the space around each name and command taken off. */
export type ProjectCommands = {
  commands: ProjectCommand[];
};

/** One file of the project. */
export type ProjectFileMatch = {
  /** Relative to the project's folder: where a session on this computer finds the file. */
  path: string;
  /**
   * Where a cloud session of the organization's project finds the file: its repository's folder, as the cloud
   * machine names it, then the path in the repository. Only with `repositories`.
   */
  cloudPath?: string | null;
  /** Git tracks the file, so a fresh clone of its repository has it. */
  tracked?: boolean;
  /** Git ignores the file. */
  ignored?: boolean;
};

export type ProjectMemory = "shared" | "repository" | "off" | (string & {});

/** A project as the engine keeps it, with no space around the name and the script. */
export type ProjectSettings = {
  project: Project;
  pinned: boolean;
  /** `listProjects` leaves out an archived project. Its sessions and files stay. */
  archived: boolean;
  /** The shell script that runs in each new worktree of the project before the agent's first turn. */
  setup?: string | null;
  /**
   * The names of the secrets that [`Project::cloud`] has. A cloud session gets them, and a session here does not.
   * Empty: that project has none of its own. Absent: the folder has no `cloud`, or the engine could not ask.
   */
  missingSecrets?: string[] | null;
  /** Only from a server with the `sharedMemory` feature. */
  sharedMemory?: ProjectMemory | null;
};

/** `projectsChanged`: projects in the same way as `sessionsChanged`, archived ones too. */
export type ProjectsChanged = {
  reset?: boolean;
  more?: boolean;
  projects?: Project[];
  /** The ids of projects that are gone, or that the person can no longer see. */
  removed?: string[];
  /**
   * The clones that changed, each by its `id`. After a `reset`: those that run, and those that ended a short time
   * ago. Only a Nexus app on the engine gets them.
   */
  clones?: ProjectClone[];
};

export type PromptKind = "approval" | "question" | "ui" | "signIn" | (string & {});

/** One decision a prompt accepts. */
export type PromptOption = {
  decision: Decision;
  /** For people. */
  label: string;
  /** The rule that `allowAlways` adds, when it adds one. */
  rule?: string | null;
};

/** One question of a prompt whose kind is `question`. */
export type PromptQuestion = {
  /** What `answers` calls it. Opaque: do not show it. */
  name: string;
  question: string;
  /** A short label for it, such as for a tab. */
  header?: string | null;
  /** The choices the agent offers. The person may always answer in their own words. Empty: only in their own words. */
  options: QuestionOption[];
  /** The person may pick more than one. */
  multiple: boolean;
  /** The answer is a secret: hide it while the person types, and leave it out of `message`. */
  secret: boolean;
};

/** The agent that a session's agent proposes. */
export type ProposedAgent = {
  name: string;
  /** The command as the proposal has it. Absent with a `problem`: `profile` still has it. */
  command?: string | null;
  /** The file that runs, with every link followed. */
  program?: string | null;
  /** Each argument, as the program gets it. No shell reads them. */
  args: string[];
  /** Where it runs. */
  folder: CustomAgentFolder;
  /** The names of the environment variables that it asks for. Never a value. */
  environment: string[];
  /** The groups of Nexus tools that it gets, such as `memory`. */
  tools: string[];
  /** The whole proposal, as the agent wrote it. */
  profile: string;
};

/** A pull request, or a merge request, of the session's branch. */
export type PullRequest = {
  number: number;
  title: string;
  url: string;
  state: PullRequestState;
};

/** What the person does on a pull request, under their own name on the host. */
export type PullRequestChange = {
  kind: "comment";
  body: string;
} | {
  kind: "reply";
  thread: string;
  body: string;
} | {
  kind: "resolve";
  thread: string;
} | {
  kind: "reopen";
  thread: string;
} | {
  kind: "stopAutomaticMerge";
};

export type PullRequestCheck = {
  name: string;
  state: CheckState;
  /** Its page on the web. */
  url?: string | null;
  /** A merge needs it. Only `getPullRequest` says so. */
  required?: boolean;
};

export type PullRequestComment = {
  id: string;
  author: string;
  /** Markdown. */
  body: string;
  at?: Time | null;
  url?: string | null;
};

/** One pull request, or a merge request of GitLab. */
export type PullRequestFacts = {
  url: string;
  codeHost: CodeHost;
  number: number;
  title: string;
  /** `draft` is an open one that is not ready for review. */
  state: PullRequestState;
  /** The branch it merges from. Absent: the host did not say. */
  branch?: string | null;
  /** The branch it merges into. */
  base?: string | null;
  /** What its reviews say together. Absent: the repository asks for no review. */
  review?: ReviewDecision | null;
  /** Whether it has conflicts with its base branch. Absent: the host still works it out. */
  conflicts?: boolean | null;
  /** The latest run of each check. */
  checks: PullRequestCheck[];
  /** The latest review of each reviewer. */
  reviews: PullRequestReview[];
};

export type PullRequestFooter = {
  text: string;
  /** Leave it out on a repository that is not the person's own. */
  ownReposOnly?: boolean;
};

/** `pullRequestNews`: what changed for the better or the worse, once, for a notification. The first read is no news. */
export type PullRequestNews = {
  session: string;
  url: string;
  /** One for each thing that is new, in no order. */
  news: NewsItem[];
  /** The agent got it as a message, so the person has nothing to do. */
  agentTold: boolean;
};

/** A pull request with its talk and its merge, read from the host for this call. */
export type PullRequestPage = {
  pullRequest: PullRequestFacts;
  /** The id of its last commit. `mergePullRequest` takes it. */
  head: string;
  /** The comments on the whole pull request, oldest first: the last 100. */
  comments: PullRequestComment[];
  /** The comments on places in its diff: the first 100 threads. */
  threads: ReviewThread[];
  merge: MergeOffer;
};

export type PullRequestReview = {
  /** The next review of the same person has another id. */
  id: string;
  author: string;
  state: ReviewState;
  /** Markdown. Empty for a review with no words. */
  body: string;
  at?: Time | null;
};

export type PullRequestState = "draft" | "open" | "merged" | "closed" | (string & {});

/** What happens to a session's pull requests. None of it is activity of the session. */
export type PullRequestsChange = {
  kind: "found";
  url: string;
} | {
  kind: "attach";
  urls: string[];
} | {
  kind: "detach";
  urls: string[];
} | {
  kind: "merged";
  number: number;
  /** It goes to the archive too. */
  archive?: boolean;
};

/**
 * `pullRequestsChanged`: the first pushes carry `reset` and every session with a pull request, in pages, with `more`
 * until the last page. Later pushes carry `sessions` to add or replace, and `removed` ids.
 */
export type PullRequestsChanged = {
  reset?: boolean;
  more?: boolean;
  sessions?: WatchedPullRequests[];
  removed?: string[];
};

/** A message the server sends on its own. A push of a subscription carries its `sub`. */
export type Push = {
  /** The push's name, such as `sessionEvents`. */
  event: string;
  sub?: number | null;
  payload: unknown;
};

/** A branch on a repository, such as `feat` on `github.com` and `owner/name`. */
export type PushedBranch = {
  host: string;
  repository: string;
  branch: string;
  /** When the agent first pushed it. */
  at: Time;
};

/** One choice of a question. */
export type QuestionOption = {
  /** The words that `answers` takes. */
  label: string;
  description?: string | null;
};

/** What to do to a queued message. */
export type QueueChange = {
  kind: "edit";
  text: string;
  /**
   * The `attachment` ids of uploads to add to the message. It keeps the ones it has.
   * Only for a server with the `sessionLifecycle` feature.
   */
  attachments?: string[];
} | {
  kind: "move";
  position: number;
} | {
  kind: "hold";
  held: boolean;
} | {
  kind: "sendNow";
} | {
  kind: "cancel";
};

/** A message that waits for its turn. Whoever may read the session may read it. */
export type QueuedMessage = {
  /** The id its turn will have. `changeQueuedMessage` takes it as `message`. */
  turn: string;
  text: string;
  /** It waits until a person lets it go: a person held it, or the turn before it was stopped or failed. */
  held: boolean;
  /**
   * Who holds it, only while it is `held`, from a server with the `queueHeldBy` feature. A person's hold counts first.
   * Resume lets go what the engine keeps. It leaves what a person holds, or a holder that the app does not know.
   */
  heldBy?: HeldBy | null;
  /** Why the server could not start it, such as a limit that was reached. It is `held` then. */
  error?: ErrorObject | null;
};

export type ReadNotesForCloudArgs = {
  /**
   * The hosted URL of the repository that the session works on, such as `https://github.com/acme/web`. Absent: the
   * session has no repository.
   */
  repository?: string | null;
};

export type ReadSessionFileAnswer = {
  content: string;
  encoding: Encoding;
  /** The whole file's size. */
  size: Bytes;
  /** The whole file's hash, in lowercase hex. It changes between two pages when the file does. */
  sha256: string;
  /**
   * Read again with this `offset` for the next range. `null` at the end of the file. A `utf8` range ends between two
   * characters, so it can be shorter than `length`.
   */
  nextOffset?: Bytes | null;
  /**
   * What the file is by its name, such as `image/png`, `video/mp4` or `application/pdf`. Absent for a name that says
   * nothing. An app checks `size` before it reads all of a picture or a video.
   */
  mediaType?: string | null;
};

export type ReadSessionFileArgs = {
  session: string;
  path: string;
  /** Where the range starts, in bytes. Absent: 0. */
  offset?: Bytes | null;
  /** The range's length in bytes, at most `limits.fileBytes`. Absent: that limit. */
  length?: number | null;
};

/** A read of a file that an answer of the session names, wherever it is on the session's computer. */
export type ReadSessionOutputArgs = {
  session: string;
  /** Relative to the session's folder, absolute, or from the home folder with `~/`. */
  path: string;
  /** Where the range starts, in bytes. Absent: 0. */
  offset?: Bytes | null;
  /** The range's length in bytes, at most `limits.fileBytes`. Absent: that limit. */
  length?: number | null;
};

export type ReadTaskOutputAnswer = {
  /** The end of what the command wrote, at most 8 KiB. */
  output: string;
  /** All that it wrote so far. */
  totalBytes: Bytes;
  /** `output` does not have all of it. */
  truncated: boolean;
};

export type ReadTaskOutputArgs = {
  session: string;
  /** The id of a command in the background. */
  task: string;
};

export type RefreshAuthAnswer = {
  expiresAt?: Time | null;
};

export type RefreshAuthArgs = {
  token: string;
};

/** What the new session is to the one it comes from. */
export type RelatedStart = {
  kind: "fork";
  /** The `turnEnd` event to go on from: its `seq`. Absent: the latest turn. */
  after?: Seq | null;
  /** Go on with this agent, on the person's own plan. Absent: the same agent, and the same payer. */
  agent?: string | null;
  /** The plan account that pays. It needs `agent`. Absent: the agent's own sign-in. */
  account?: string | null;
} | {
  kind: "sideChat";
} | {
  kind: "child";
  text: string;
};

export type RemoveProjectArgs = {
  project: string;
  idempotencyKey: string;
};

/** A repository inside a session's folder. */
export type Repository = {
  /** Relative to the session's folder: the `repo` of other calls. */
  path: string;
  /** Absent on a detached `HEAD`. */
  branch?: string | null;
  /** What a commit would take. */
  uncommitted?: DiffTotal | null;
};

/** One repository of a project that the engine clones. */
export type RepositoryClone = {
  /** GitHub's `owner/name`. */
  source: string;
  state: RepositoryCloneState;
  /** Why it failed. */
  error?: ErrorObject | null;
};

export type RepositoryCloneState = "waiting" | "running" | "done" | "failed" | (string & {});

export type ResizeTerminalArgs = {
  session: string;
  terminal: string;
  cols: number;
  rows: number;
  idempotencyKey: string;
};

export type ResolveSessionStartAnswer = {
  start: SessionStart;
  choices: StartChoices;
  /**
   * The signed-in account this start is for, as the server names it. Send it back in `createSession`. A server whose
   * connections each have one account leaves it out.
   */
  account?: string | null;
};

export type RestoreSessionFilesAnswer = {
  /** How many files changed, or would change. */
  files: number;
  /**
   * Files that stay as they are, for nothing shows that the agent made them so: their paths in the session's
   * folder, 200 at most. Without it, none stays.
   */
  stayed?: string[];
  /** How many stay. */
  stayedCount?: number;
  /**
   * The files that changed after the agent's last turn, and lose that change because an older one comes back. Nothing
   * shows who changed them. At most 200 paths.
   */
  edited?: string[];
  /** How many files lose such a change. Absent: this server does not say, so there can be some. */
  editedCount?: number | null;
};

export type RestoreSessionFilesArgs = {
  session: string;
  /** The `turnEnd` event whose files come back: its `seq`. */
  after: Seq;
  /** Only counts the files, and names those that would stay and those that would lose a change. */
  dryRun?: boolean;
  idempotencyKey: string;
};

/** A proposal as it is now. Show all of it before the person decides. */
export type ReviewCustomAgentAnswer = {
  /**
   * `approveCustomAgent` takes it, and approves exactly what this answer shows. A later review replaces it. Absent:
   * the person can only decline, and `problem` says why.
   */
  review?: string | null;
  problem?: string | null;
  proposed: ProposedAgent;
  /** What the person must know of an agent of their own. Show it with the review. */
  warning: string;
};

export type ReviewCustomAgentArgs = {
  /** The `id` of a session's request with the kind `customAgent`. */
  request: string;
};

export type ReviewDecision = "approved" | "changesRequested" | "required" | (string & {});

export type ReviewState = "approved" | "changesRequested" | "commented" | "dismissed" | "pending" | (string & {});

export type ReviewThread = {
  id: string;
  /** The file, from the top of the repository. */
  path?: string | null;
  line?: number | null;
  resolved: boolean;
  /** Its lines changed since. */
  outdated: boolean;
  /** The person may answer it. */
  canReply: boolean;
  /** The person may resolve it, or open it again when it is resolved. */
  canResolve: boolean;
  /** Oldest first: the first 50. */
  comments: PullRequestComment[];
};

/** A pull request that a session reviews. */
export type ReviewedPull = {
  number: number;
  url: string;
};

export type RevokeCustomAgentArgs = {
  /** The agent's `id`. */
  agent: string;
  idempotencyKey: string;
};

export type RewindSessionArgs = {
  session: string;
  /** The `user` event to go back to: its `seq`. */
  to: Seq;
  idempotencyKey: string;
};

export type RewindSessionWithFilesAnswer = {
  /** How many files changed, or would change. */
  files: number;
  /** The files that stay as they are, for nothing shows that the agent made them so. At most 200 paths. */
  stayed: string[];
  /** How many files stay. */
  stayedCount: number;
  /**
   * The files that changed after the agent's last turn, and lose that change because an older one comes back. Nothing
   * shows who changed them. At most 200 paths.
   */
  edited: string[];
  /** How many files lose such a change. */
  editedCount: number;
};

export type RewindSessionWithFilesArgs = {
  session: string;
  /** The `user` event to go back to: its `seq`, as in `rewindSession`. */
  to: Seq;
  /**
   * The `turnEnd` event whose files come back: its `seq`, as in `restoreSessionFiles`. It must be the last turn that
   * ended before `to`.
   */
  after: Seq;
  /** Only says what would happen to the files. */
  dryRun?: boolean;
  idempotencyKey: string;
};

/** The answer that gives the session's row after the change. */
export type RowAnswer = {
  row: SessionRow;
};

export type RunAppActionAnswer = {
  /** The run's id, for `undoAppAction`. Absent when the action cannot be undone. */
  run?: string | null;
  result?: unknown;
};

export type RunAppActionArgs = {
  action: string;
  args?: {
    [key: string]: unknown;
  };
  /** The `nexus.confirmToken` of a `confirmation_required` error, once the person agrees. */
  confirm?: string | null;
  idempotencyKey: string;
};

export type RunSessionGitArgs = {
  session: string;
  action: GitAction;
  /** A repository inside the session's folder, by its path in `repositories` of `getSessionGit`. */
  repo?: string | null;
  idempotencyKey: string;
};

/** A schedule, without its prompt: a prompt can be long, and `getSchedule` has it. */
export type Schedule = {
  id: string;
  project: string;
  /** Absent: the project is closed. */
  projectName?: string | null;
  title: string;
  agent: string;
  /** Absent: the agent's own. */
  model?: string | null;
  /** Absent: the model's own. */
  effort?: string | null;
  mode: string;
  provider: string;
  worktree: boolean;
  /** In a project that is a folder of repositories: the one that each run's worktree comes from, by its folder's name. */
  repo?: string | null;
  /** Absent: this version of the engine cannot read it. See `newer`. */
  when?: ScheduleTimes | null;
  enabled: boolean;
  runsPerDay: number;
  catchUp: boolean;
  overlap: ScheduleOverlap;
  timeoutMinutes?: number | null;
  /** Absent: it is off, or it runs only when started. */
  nextRunAt?: Time | null;
  /** The last runs, the newest first. */
  runs: ScheduleRun[];
  /** Absent: its webhook is off. */
  webhook?: ScheduleWebhook | null;
  createdAt: Time;
  /** The session whose agent added it. Absent: the person did. */
  createdBy?: string | null;
  /** An agent added it, and it does not run before the person turns it on. */
  waitsForPerson?: boolean;
  /** A newer Nexus wrote it. This one can only turn it off or delete it, and some of its facts can be missing. */
  newer?: boolean;
  /** The bot that runs it now. It is off here, and stays in the list so the person can find that bot. */
  movedToBot?: string | null;
};

export type ScheduleAnswer = {
  schedule: Schedule;
};

/** The arguments of `deleteSchedule` and `runSchedule`. */
export type ScheduleCommandArgs = {
  schedule: string;
  idempotencyKey: string;
};

export type ScheduleOverlap = "skip" | "queue" | "allow" | (string & {});

/** One run, or one that did not start. */
export type ScheduleRun = {
  at: Time;
  trigger: ScheduleTrigger;
  status: ScheduleRunStatus;
  /** The session it started. */
  session?: string | null;
  /** Why it was skipped or failed, for the person. */
  note?: string | null;
};

export type ScheduleRunStatus = "started" | "skipped" | "failed" | (string & {});

/** When a schedule runs. Its days and its clock are those of the engine's computer. */
export type ScheduleTimes = {
  kind: "interval";
  minutes: number;
} | {
  kind: "weekly";
  /** `0` is Sunday and `6` is Saturday. At least one. */
  days: number[];
  /** Minutes after midnight: `540` is 09:00. */
  minute: number;
} | {
  kind: "manual";
};

export type ScheduleTrigger = "time" | "webhook" | "now" | (string & {});

/** A webhook that is on. A `POST` to its address with `Authorization: Bearer <token>` starts a run. */
export type ScheduleWebhook = {
  /** An address on the engine's computer, which only a program there can call. Absent: the engine does not listen yet. */
  url?: string | null;
};

/** `schedulesChanged`: schedules in the same way as `sessionsChanged`, in one push. */
export type SchedulesChanged = {
  reset?: boolean;
  schedules?: Schedule[];
  /** The ids of schedules that are gone. */
  removed?: string[];
  /**
   * The server has a sign-in and does not know yet whose it is, so schedules of that person can be missing. Each push
   * says it anew. Only from a server with the `schedulesByPerson` feature.
   */
  personUnknown?: boolean;
};

export type SearchBy = "name" | "text" | (string & {});

export type SearchProjectFilesAnswer = {
  /** By `path`. */
  matches: ProjectFileMatch[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type SearchProjectFilesArgs = {
  /** The project's id on the engine's computer. */
  project: string;
  /** Plain text. It matches in any letter case. */
  query: string;
  /** Only `name`: files whose path holds the query. */
  by: SearchBy;
  /**
   * The organization's project's repositories, as GitHub's `owner/name`, in the project's order. Given: only the
   * files in the project folder's clones of these repositories match, and each match has its `cloudPath`. A
   * clone is a folder right inside the project's folder whose `origin` is the repository, or the project's folder
   * itself.
   */
  repositories?: string[];
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most `limits.searchMatches`. */
  limit?: number | null;
};

export type SearchSessionFilesAnswer = {
  matches: FileMatch[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

export type SearchSessionFilesArgs = {
  session: string;
  /** Plain text. It matches in any letter case, or only as written with `caseSensitive`. */
  query: string;
  by: SearchBy;
  /** Only files in this folder. Absent or empty: the whole session's folder. */
  path?: string;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most `limits.searchMatches`. */
  limit?: number | null;
  /** Only for a server with the `fullWorkspace` feature. */
  caseSensitive?: boolean;
};

export type SendSessionMessageAnswer = {
  /** The id the message's turn has, or will have. */
  turn: string;
  /** The message waits in the queue. `false`: it started a turn, or joined the one that runs. */
  queued: boolean;
  /** Its place in the queue, from 1, when it waits. */
  position?: number | null;
};

export type SendSessionMessageArgs = {
  session: string;
  text: string;
  /** Attachments from `uploadAttachment`. */
  attachments?: string[];
  /** The turn's id, when Gateway gave the message one while the person's computer was offline. Only Gateway sends it. */
  turn?: string | null;
  /**
   * A chat: the slug of the team that pays for the answer. Absent: the person's default.
   * Only for a server with the `chatSettings` feature.
   */
  team?: string | null;
  /**
   * A chat: whether the model may search the web, from this message's turn on. Absent: as it is.
   * Only for a server with the `chatSettings` feature.
   */
  webSearch?: boolean | null;
  /**
   * When the message reaches the agent while a turn runs. Absent: `wait`.
   * Only for a server with the `messageDelivery` feature.
   */
  delivery?: MessageDelivery | null;
  idempotencyKey: string;
};

/** An event's number in its session. It starts at 1 and has no gaps. */
export type Seq = number;

/** A frame from a server to an app. */
export type ServerFrame = {
  hello: ServerHello;
} | {
  id: number;
  ok: {
    [key: string]: unknown;
  };
} | {
  id?: number | null;
  error: ErrorObject;
} | Push;

/** The server's hello. */
export type ServerHello = {
  /** The message format the server speaks on this connection. */
  protocol: number;
  server: ServerInfo;
  /** The optional parts the server offers. An app uses a feature only when the server lists it. */
  features?: Feature[];
  limits: Limits;
  /** Who the connection acts for. Absent on an engine that signs nobody in. */
  auth?: Auth | null;
  /** The server's clock, for relative times. */
  now: Time;
};

/** Which server answered, and the name of this connection in its logs. */
export type ServerInfo = {
  kind: ServerKind;
  version: string;
  /** Names this connection in the server's logs. Show it in an app's diagnostics. */
  connection: string;
  /** An engine names its machine. */
  machine?: string | null;
};

export type ServerKind = "gateway" | "engine" | (string & {});

/** A change that a session's agent made in the app and that can still be undone. */
export type SessionAction = {
  /** `undoSessionAction` takes it. */
  run: string;
  /** The action's id, such as `session.archive`. */
  action: string;
  /** What the agent did, such as "archived 2 sessions". */
  text: string;
  at: Time;
  /** The undo is gone after this time. */
  until: Time;
};

export type SessionArgs = {
  session: string;
};

/**
 * `sessionChanges`: the whole list, in pages. The first page carries `reset`, and each page but the last `more`.
 * After a change, the list comes again from a page with `reset`. It also comes again, maybe with nothing new in it,
 * when git's state changed: the branch, its commits, how it stands against other branches, or the local branches.
 * Then read `getSessionGit` again.
 */
export type SessionChanges = {
  session: string;
  reset?: boolean;
  more?: boolean;
  files: ChangedFile[];
  /** Over every page. */
  total: DiffTotal;
};

/** A command on one session, with no other argument. */
export type SessionCommandArgs = {
  session: string;
  idempotencyKey: string;
};

/** The agent of the person's own that a session runs on. */
export type SessionCustomAgent = {
  /**
   * As in `listCustomAgents`. An agent that is not there any more was revoked: its sessions stay readable, and take
   * no message.
   */
  id: string;
  /** Absent: the server cannot read it. */
  name?: string | null;
};

/** `sessionDelta`: streamed text of one item, before its final event. Deltas are never stored. */
export type SessionDelta = {
  session: string;
  delta: Delta;
};

/** More facts about a session. A field that is absent, false or 0 does not apply. */
export type SessionDetails = {
  /** The id that its cloud machine itself gives it. Only in a list with `within`. `id` is its name in every call. */
  machineSession?: string | null;
  status: SessionStatus;
  /** Who pays, by the id that a start takes as `provider`: `nexus`, `subscription:claude:own` or a saved provider. */
  provider: string;
  /** The person's other sign-in of the agent, when the session runs on one. Absent: the agent's own. */
  account?: string | null;
  /**
   * The person picked the organization's own key for this session, which started on their plan. The plan pays again from
   * the first message after this time. Absent: `provider` is who pays until the person changes it.
   */
  planPaysFrom?: Time | null;
  /**
   * The person let Nexus's own agent go on with this session on credits. This agent goes on again at `planPaysFrom`,
   * on the plan.
   */
  planAgent?: string | null;
  /** The person picked the paid credits of their plan for this session. They pay past the plan's limit until this time. */
  planCreditsUntil?: Time | null;
  /** What it cost so far, as the agent reports it. On the person's plan, an estimate at API prices. */
  costUsd: number;
  /** How full the agent's context is, and its size. */
  contextTokens?: number | null;
  contextWindow?: number | null;
  /** Its own git worktree. Absent: it works in its project's folder. */
  worktree?: SessionWorktree | null;
  /** The addresses of the pull requests it opened, oldest first. */
  pullRequests?: string[];
  /** The one of `pullRequests` to show: the latest that it opened or that the person linked. */
  pullRequest?: string | null;
  /** The pull request that it reviews. */
  review?: ReviewedPull | null;
  /** Who started it, when it has a `parent`: `agent`, `person` or `crew`. */
  startedBy?: string | null;
  /** The session that it is a fork of. It may be deleted since. */
  source?: string | null;
  /** The same for the sessions that were started together. */
  group?: string | null;
  /** It is in another project than its `parent`. */
  crossProject?: boolean;
  /** Its agent may start sessions of its own. */
  orchestration?: boolean;
  /** It is too deep below other sessions for `orchestration`. */
  atDepthLimit?: boolean;
  /** Its agent's process runs, also between turns. False: the next message starts it. */
  loaded?: boolean;
  /** The mode that its running agent started in. `mode` is the one in force. */
  startedMode?: string | null;
  /** Its agent's requests that wait on the person: to start a session, or to change the app. */
  openRequests?: number;
  /** The sessions that its agent waits on, also while its turn runs. */
  waitsOn?: string[];
  /** The results of the sessions it started that its agent has not read. */
  unreadResults?: number;
  /** Why it runs no turn by itself: `person`, `parent` or `fault`. Absent: it may. */
  halted?: string | null;
  /** The sessions of its tree reached a limit, and run no turn by themselves until a person writes to the first one. */
  paused?: boolean;
  /** The limit was what the tree may spend. */
  spendLimit?: SpendLimit | null;
  /** The chats beside it. They have no row of their own. */
  sideChats?: SideChat[];
};

export type SessionDirectory = {
  /** The sessions, as the directory orders them. Empty with `unavailable`. */
  sessions: DirectorySession[];
  /** Why the engine has no directory to read. Absent when it has one, even an empty one. */
  unavailable?: DirectoryUnavailable | null;
};

/** `sessionEvents`: a page of stored events, in `seq` order with no gaps. */
export type SessionEvents = {
  session: string;
  events: StoredEvent[];
};

export type SessionFinish = "sendBack" | "merge" | "keep" | "discard" | "close" | (string & {});

/** A session's folder as git sees it, or the repository that `repo` names. */
export type SessionGit = {
  /** False: the folder has no git repository, and the other fields are empty. */
  repository: boolean;
  /** Absent on a detached `HEAD`. */
  branch?: string | null;
  /** The local branches the session can switch to, most recent first. */
  branches?: string[];
  /** The branch it tracks, as last fetched. Absent before the first push. */
  upstream?: Tracking | null;
  /** The branch the session started from. */
  base?: Tracking | null;
  /**
   * The branch that `against` `base` compares with, such as `origin/main`. Absent when the branch has no other to
   * compare with: then `base` is the last commit.
   */
  baseBranch?: string | null;
  /** The turns whose changes `against` can give, oldest first: the number of each one's `turnEnd` event. */
  recordedTurns?: Seq[];
  /** What a commit would take. */
  uncommitted?: DiffTotal | null;
  /** The branch's newest commits, newest first. */
  commits?: Commit[];
  pullRequests?: PullRequest[];
  /** The repositories right inside the folder, when the folder itself has none. The ones with changes come first. */
  repositories?: Repository[];
  /**
   * The repository's remotes, `origin` first. Empty: there is nowhere to push. Absent: there is no repository,
   * the server has no `gitSetup` feature, or the caller is not the owner.
   */
  remotes?: GitRemote[] | null;
  /** The folder's full path on the session's computer. Only the owner gets it. */
  folder?: string | null;
};

export type SessionKind = "code" | "chat" | (string & {});

/** `sessionLive`: the catch-up has ended. Live events and deltas follow. */
export type SessionLive = {
  session: string;
  /** The last stored `seq` now. */
  head: Seq;
  /** The text that streams now, each item's whole text so far. */
  partials: Delta[];
  prompts: OpenPrompt[];
  turn?: Turn | null;
  /**
   * The messages that wait for their turn, the next one first. A server that sends it also sends `sessionQueue` when
   * it changes. Absent: the server does not say, and the row's `queued` only counts them.
   */
  queue?: QueuedMessage[] | null;
  /**
   * What the agent asks the person for beside its prompts, the oldest first. A server that sends it also sends
   * `sessionRequests` when it changes. Absent: the server does not say.
   */
  requests?: SessionRequest[] | null;
  /** What the agent changed in the app that can still be undone. It comes with `requests`. */
  actions?: SessionAction[] | null;
  /**
   * The message that the session starts with. Only while the session has no event, also after a start that failed.
   * No push says that it is gone: drop it at the session's first event. Absent: there is none, or the server does
   * not say.
   */
  firstMessage?: FirstMessage | null;
};

export type SessionMerge = {
  kind: SessionMergeKind;
  /** The session's branch. */
  branch: string;
  /** The branch that has its work now: of its parent, or the one the session's branch was made from. */
  into: string;
  /** The merge commit. After `merged`. */
  commit?: string | null;
  /** The files that conflict. After `conflict`. */
  paths?: string[];
};

export type SessionMergeKind = "merged" | "upToDate" | "conflict" | (string & {});

/** What a session has of pull requests, on any repository. */
export type SessionPullRequests = {
  /** The pull requests that are linked to the session, the latest last. */
  pullRequests?: LinkedPullRequest[];
  /** The branches the session's agent pushed, oldest first. An app finds the pull request of each with them. */
  pushedBranches?: PushedBranch[];
};

/** `sessionQueue`: the messages that wait changed. It carries all of them, as in `sessionLive`. */
export type SessionQueue = {
  session: string;
  queue: QueuedMessage[];
};

/** One request to the person. `answerSessionRequest` answers it by its `id`. */
export type SessionRequest = {
  id: string;
  kind: SessionRequestKind;
  /** With `startSession`: the session that the agent wants to start. */
  start?: AskedStart | null;
  /** With `runAction`: the action that the agent wants to run. */
  action?: AskedAction | null;
};

/** The person's answer. The first three answer a request to start a session, the last two a request to run an action. */
export type SessionRequestAnswer = {
  kind: "new";
  /** Where: `computer` or `cloud`. Absent: the place that the request names. */
  place?: StartPlace | null;
  /** Do the same for each later request in this project. */
  remember?: boolean;
  /** With `remember`: where those start. */
  later?: StartPlace | null;
} | {
  kind: "here";
  /** Do the same for each later request in this project. */
  remember?: boolean;
} | {
  kind: "dismiss";
} | {
  kind: "approve";
} | {
  kind: "decline";
};

export type SessionRequestKind = "startSession" | "runAction" | "customAgent" | (string & {});

/**
 * What a session's agent waits for the person to answer, and what it changed in the app that can still be undone.
 * Whoever may read the session may read it. Only the person's app may answer or undo.
 */
export type SessionRequests = {
  session: string;
  /** The requests that wait, the oldest first. */
  requests: SessionRequest[];
  /** The changes that `undoSessionAction` can take back, the oldest first. */
  actions: SessionAction[];
};

/** One session, as lists and `getSession` give it. */
export type SessionRow = {
  /** Opaque. Do not parse it. */
  id: string;
  kind: SessionKind;
  title: string;
  state: SessionState;
  /** A turn is running. */
  busy: boolean;
  /** The prompts that wait on a person. */
  openPrompts: number;
  /** The messages that wait in the queue. */
  queued: number;
  where: Place;
  org?: string | null;
  /** `null`: a session with no project. Its files are in a folder that the server keeps for such sessions. */
  project?: string | null;
  /** The agent's id, such as `claude`. Kept as text: the catalog of agents grows. */
  agent?: string | null;
  model?: string | null;
  /** The session that started this one, when an agent delegated it. */
  parent?: string | null;
  archived: boolean;
  createdAt: Time;
  updatedAt: Time;
  /**
   * When a person last acted on it: made it, or sent it a message or a command. What an agent does never changes it.
   * Absent: use `createdAt`.
   */
  actedAt?: Time | null;
  /** When a person last had a reason to look: a turn ended, or the agent asked something. Absent: use `updatedAt`. */
  attentionAt?: Time | null;
  /**
   * Where people put it in their lists. A server that keeps this sends it on every row, also when all is off.
   * Absent: `updateSession` does not take `pinned`, `settled` or `snoozedUntil` here.
   */
  listing?: Listing | null;
  /** How hard the agent thinks, such as `high`. Absent: the model's default when `mode` is there, else not known. */
  effort?: string | null;
  /** What the agent may do on its own, such as `plan` or `acceptEdits`. A server that knows it always sends it. */
  mode?: string | null;
  /**
   * Fast mode: faster answers at a higher price. `configureSession` changes it.
   * Absent: this session cannot have it, because of its agent, its model or who pays, or the server does not say.
   */
  fast?: boolean | null;
  /**
   * A short name that no other session has, for people and agents to call it by. Empty: it has none.
   * A server that keeps names sends it on every row. Absent: `updateSession` does not take `name` here.
   */
  name?: string | null;
  /** How the latest turn ended. Absent while a turn runs, and when none ran. */
  lastTurn?: LastTurn | null;
  /** The session that this one is a fork of. It may be deleted since. Absent: it is no fork. */
  forkOf?: string | null;
  /** The person's plan refused the last turn at its usage limit. Absent once they send a message. */
  limited?: Limited | null;
  /** What still runs after the turn ended. Absent while a turn runs, and when nothing does. */
  background?: Background | null;
  /** A wake-up the agent set for itself. */
  wake?: Wake | null;
  /** The session that handed its work to this one, as it was then. */
  handoffFrom?: HandoffFrom | null;
  /**
   * The agent of the person's own that it runs on. `agent` is then `acp`. Only an app that lists the `customAgents`
   * feature gets such a session.
   */
  customAgent?: SessionCustomAgent | null;
  /** More facts, in a list that asked for `details`. A server without the `sessionDetails` feature never sends it. */
  details?: SessionDetails | null;
  /** It started with `incognito`: the server keeps nothing of it after it closes. */
  incognito?: boolean;
};

/**
 * The start the server would use, or used. It leaves out `project`, `text` and `attachments`: they are always the
 * caller's own. To start exactly what a preview showed, send its values as the intent.
 */
export type SessionStart = {
  where: StartPlace2;
  agent: StartText;
  /** `null`: the agent's default model. */
  model: StartText;
  /** `null`: the model's default. */
  effort: StartText;
  mode: StartText;
  /** `null`: the agent's own sign-in. */
  provider: StartText;
  /**
   * The plan account that pays, as in the intent. In a preview without one: where new sessions start now. `null`: no
   * plan pays, or the server picks the account only as the agent starts. Absent: no `planAccount` feature.
   */
  planAccount?: StartText | null;
  worktree: StartFlag;
  /** `null`: no worktree. */
  base: StartText;
  /** `null`: no worktree, or a name made from the first message. */
  branch: StartText;
  /** `null`: not a review. */
  review: StartText;
};

export type SessionState = "starting" | "running" | "stopped" | "failed" | (string & {});

export type SessionStatus = "idle" | "starting" | "running" | "waiting" | "interrupted" | "failed" | (string & {});

export type SessionToOwn = {
  session: string;
  /**
   * The id that the same session has in the other app, when it is not the same one. A later delete of the session then
   * also deletes the saved points under that id.
   */
  was?: string | null;
};

/** One tool the session's agent can call. */
export type SessionTool = {
  name: string;
  /** What it does, in the tool's own words. */
  description?: string | null;
  /** The MCP server it comes from. Absent: Nexus's own tool, or the agent's. */
  server?: string | null;
  /** The app features it needs. Empty: it runs with no app. */
  requires: Feature[];
  /** Every feature it needs is there now: a connected app offers it. */
  available: boolean;
};

/** The git worktree that a session works in. */
export type SessionWorktree = {
  branch: string;
  /** What the branch started from, such as `origin/main`. */
  base: string;
  /**
   * It is off the disk. The session can be read, and runs no more. A `borrowed` one can come back, and then the session
   * runs again.
   */
  removed?: boolean;
  /**
   * Another app made the folder and its branch, so they stay when the session goes. `changeSessionWorktree` does not
   * remove it.
   */
  borrowed?: boolean;
  /** What the branch changed against `base`, as the last turn left it. Only of a session with a `parent`. */
  changes?: DiffTotal | null;
};

/**
 * `sessionsChanged`: the first pushes carry `reset` and the whole list, in pages, with `more` until the last page.
 * Later pushes carry `rows` to add or replace and `removed` ids. A removed session is not in this list now. That is no
 * proof that it was deleted.
 */
export type SessionsChanged = {
  reset?: boolean;
  more?: boolean;
  rows?: SessionRow[];
  removed?: string[];
  /**
   * The server has a sign-in and does not know yet whose it is, so sessions of that person can be missing.
   * Each push says it anew. Only from a server with the `sessionsByPerson` feature.
   */
  personUnknown?: boolean;
};

/** The name and email for every repository on the computer that has none of its own. */
export type SetGitIdentityArgs = {
  name: string;
  email: string;
  idempotencyKey: string;
};

export type SetProjectCommandsArgs = {
  /** As in `getProjectCommands`. */
  project?: string | null;
  session?: string | null;
  /** The whole list, in the person's order. It replaces the one before. */
  commands: ProjectCommand[];
  idempotencyKey: string;
};

export type SetScheduleWebhookAnswer = {
  /** Absent: the webhook is off now. */
  webhook?: NewScheduleWebhook | null;
};

export type SetScheduleWebhookArgs = {
  schedule: string;
  /** `true` makes a new token each time, and the token before it stops working. */
  on: boolean;
};

export type SetSharedMemoryArgs = {
  on: boolean;
  /**
   * The person knows that agents stop using their notes. Without it, turning off with notes in the store gets
   * `confirmation_required`, with `nexus.notes`: how many.
   */
  confirmed?: boolean;
  idempotencyKey: string;
};

/** `sharedMemoryChanged`: what changed since the last push, whoever changed it. */
export type SharedMemoryChanged = {
  /** Forget the notes of the earlier pushes: these are all of them. */
  reset: boolean;
  /** The next push has more of the same change. */
  more: boolean;
  /**
   * Whether shared memory is on. Off: agents neither read nor save notes, and `notes` is empty. The notes stay on
   * the computer.
   */
  on: boolean;
  /** How many note files on the computer do not read. No note here stands for them. */
  unreadable: number;
  /** Notes to add, or to put in the place of the ones with the same `id`. The newest come first. */
  notes: Note[];
  /** The ids of the notes that are gone. */
  removed: string[];
};

/** A chat beside a session. */
export type SideChat = {
  id: string;
  /** The id that its cloud machine itself gives it, as in the details of a session. */
  machineSession?: string | null;
  status: SessionStatus;
  updatedAt: Time;
  /** As on a row. */
  attentionAt?: Time | null;
  limited?: Limited | null;
};

export type SignInAgentAnswer = {
  /** The `id` of the agent's `signIn`. */
  signIn: string;
};

export type SignInAgentArgs = {
  /** As in [`WatchAgentsArgs`]. */
  machine?: string | null;
  agent: string;
  /** The account to sign in, or to sign in again. Empty or absent: the agent's own. */
  account?: string | null;
  /** Adds an account. It takes no `account`. */
  new?: boolean;
  /** Absent: the server picks what works on its computer. */
  mode?: SignInMode | null;
  idempotencyKey: string;
};

/** What a sign-in or a sign-out left undone. */
export type SignInAnswer = {
  /** What the store did not do, for the person. Absent: everything was done. The call itself had its effect. */
  storeError?: string | null;
  /** The error code that goes with `storeError`, when there is something to do about it: `store_unreadable`. */
  storeErrorCode?: string | null;
  /**
   * The sessions whose agent, or something it left running, did not end in time. The call still had its
   * effect, and the engine goes on trying.
   */
  stillRunning?: string[];
};

/** Whose account the engine works for from now on. */
export type SignInEngineArgs = {
  /** Gateway's address, such as `https://gateway.example.com`. */
  gateway: string;
  /** The person's Gateway token. The engine keeps it in memory only, unless `keep` is true. */
  token: string;
  /** The organization's slug, or its id when it has no slug. New sessions belong to it. */
  org: string;
  /**
   * The engine also saves the sign-in in the computer's credential store, and signs in with it when it starts.
   * It then forgets an earlier one, as it does with every sign-in. Only for a server with the `keepSignIn` feature.
   */
  keep?: boolean;
  /**
   * Who the person is, in a word that stays the same in each of their organizations, such as Gateway's id of the user.
   * When the engine worked for someone else, or does not know for whom, every agent of a session that belongs to an
   * account stops first. Absent: no agent stops. It is only a hint for whom to stop, and gives no right. Only for a server with the `signOutStopsAgents` feature.
   */
  person?: string | null;
};

export type SignInMode = "browser" | "deviceCode" | (string & {});

export type SignInState = "starting" | "waiting" | "reading" | "done" | "noPlan" | "duplicate" | "cancelled" | "timedOut" | "failed" | (string & {});

/** What the person does in a sign-in that is not final. */
export type SignInStep = {
  kind: "code";
  code: string;
} | {
  kind: "deviceCode";
} | {
  kind: "cancel";
};

export type SleepReason = "idle" | "budget" | "longestRun" | "notEnabled" | "resize" | (string & {});

/** What a tree of sessions may spend, and what it spent when that stopped it. */
export type SpendLimit = {
  capUsd: number;
  spentUsd: number;
};

/**
 * The values this caller may pick for each field, for the start beside it: `model` lists the models of its agent.
 * An empty list: leave the field out. `branch` and `review` take any text, so they have no list.
 */
export type StartChoices = {
  where: PlaceChoice[];
  agent: Choice[];
  model: Choice[];
  effort: Choice[];
  mode: Choice[];
  provider: Choice[];
  worktree: boolean[];
  /** The branches a worktree can start from, the usual one first. */
  base: Choice[];
  /** The repository has more branches than `base` lists. The caller may name those too. */
  moreBases?: boolean;
};

export type StartCustomAgentAnswer = {
  session: string;
};

export type StartCustomAgentArgs = {
  /** The agent's `id`. */
  agent: string;
  project: string;
  /** The first message. */
  text: string;
  idempotencyKey: string;
};

/** A field of the start that is on or off, and where its value came from. */
export type StartFlag = {
  value: boolean;
  from: StartSource;
};

export type StartFromSessionArgs = {
  /** The session that the new one comes from. */
  session: string;
  start: RelatedStart;
  idempotencyKey: string;
};

/**
 * What the caller asks for. Leave a field out to get the default. A value that `choices` does not allow gets
 * `start_refused`, with `param` naming the field.
 */
export type StartIntent = {
  /** Absent: a session with no project, only on a server with the `noProject` feature. It has no worktree. */
  project?: string | null;
  /** The first message. It may be empty in `resolveSessionStart`, while the person still types. */
  text: string;
  /** Where to run it. */
  where?: Place | null;
  agent?: string | null;
  /** The engine also takes `default`: the agent's own model, over the one that the project or the person saved. */
  model?: string | null;
  /** The engine also takes `default`: the model's own effort. */
  effort?: string | null;
  /** What the agent may do on its own, such as `plan`. */
  mode?: string | null;
  /** The account or service that runs the model. */
  provider?: string | null;
  /**
   * The plan account that pays: an `id` from the agent's `accounts`, or as Gateway names it. It needs `agent`. Empty:
   * the agent's own sign-in. The session stays on it: the server refuses the start, or lets a turn fail, before it
   * takes another account or payer. What new sessions start on does not change. Only for a server with the
   * `planAccount` feature: another one ignores it.
   */
  planAccount?: string | null;
  /** Work in a new git worktree, not in the project's folder. */
  worktree?: boolean | null;
  /** The branch the worktree starts from. Only with a worktree. */
  base?: string | null;
  /** The name of the worktree's new branch. Only with a worktree. */
  branch?: string | null;
  /**
   * How the branch's name starts when `branch` does not name it, such as `ada/`. An engine that keeps the person's
   * own needs none.
   */
  branchPrefix?: string | null;
  /** The pull request to review: its URL. */
  review?: string | null;
  /** Attachments from `uploadAttachment`. */
  attachments?: string[];
  /**
   * Keep nothing of the session after it closes. It does not sync, reads and writes no shared memory, exports no
   * usage, and its agent keeps no history of its own. The server deletes it when it closes, and at its next start.
   * It cannot go on after its agent ends. Only for a server with the `incognito` feature: another one ignores it.
   */
  incognito?: boolean | null;
};

export type StartPlace = "computer" | "cloud" | "agent" | (string & {});

/** Where the session runs, and where that value came from. */
export type StartPlace2 = {
  value: Place;
  from: StartSource;
};

export type StartSource = "asked" | "project" | "person" | "policy" | "default" | (string & {});

/** One step of a start, on the server's clock. */
export type StartStep = {
  kind: StartStepKind;
  startedAt: Time;
  /** Absent while it runs, and on the step that failed. */
  finishedAt?: Time | null;
};

export type StartStepKind = "machine" | "connect" | "code" | "setup" | "agent" | (string & {});

/** A field of the start that holds text, and where its value came from. */
export type StartText = {
  value?: string | null;
  from: StartSource;
};

export type StopSessionArgs = {
  session: string;
  /**
   * The agent starts again with the next message, and the session's log says so.
   * Only for a server with the `sessionLifecycle` feature.
   */
  restart?: boolean | null;
  idempotencyKey: string;
};

/**
 * One stored event and its place in the session.
 *
 * It never changes. A `tool` can come again as a new event, with the same `id` and its whole input: the later one counts.
 */
export type StoredEvent = {
  seq: Seq;
  /** When the engine stored it. */
  at: Time;
  /** The turn it belongs to, when it is inside one. */
  turn?: string | null;
  /**
   * The stored message that the event is part of, on a server that keeps a chat as messages. None: the message is not
   * stored yet, such as for a tool that only started.
   */
  messageId?: string | null;
  event: EventBody;
};

/**
 * `subscriptionEnded`: the server ended one subscription and keeps the connection open. Drop its state, and do
 * not watch again unless the person asks. Codes: `access_revoked`, `session_deleted`, and any code an app does not
 * know.
 */
export type SubscriptionEnded = {
  error: ErrorObject;
};

/** The sessions that an agent starts. */
export type SubsessionSettings = {
  /** The agent of a new session can start others. A session that runs keeps what it has. */
  on: boolean;
  firstStart: SubsessionStart;
  /** Where a subsession runs when its project says nothing else. */
  runsOn: StartPlace;
  /** A subsession can run another agent than its parent. */
  otherAgents: boolean;
  /** A subsession can run in another project. */
  otherProjects: boolean;
  /** Each agent, and whether a session can start it. */
  agents: {
    [key: string]: boolean;
  };
  /** The times that watched commands can wake a session before the person writes again. Absent: no limit. */
  commandWakes?: number | null;
};

export type SubsessionStart = "ask" | "new" | "here" | (string & {});

/** As in [`SubsessionSettings`]. */
export type SubsessionsChange = {
  on?: boolean | null;
  firstStart?: SubsessionStart | null;
  runsOn?: StartPlace | null;
  otherAgents?: boolean | null;
  otherProjects?: boolean | null;
  /** Only the agents to change. */
  agents?: {
    [key: string]: boolean;
  };
  /** From 1 to 1000. 0: no limit. */
  commandWakes?: number | null;
};

/** What happens to a task of the agent: a sub-agent, or a command it runs. */
export type TaskChange = {
  kind: "stop";
  /** The task's id in the session's events. */
  task: string;
} | {
  kind: "background";
  /** The command's tool call: its id in the session's events. */
  toolCall: string;
};

/** One terminal. */
export type Terminal = {
  id: string;
  kind: TerminalKind;
  title: string;
  state: TerminalState;
  cols: number;
  rows: number;
  /** Whose keys it takes now. */
  driver: TerminalDriver;
  /** The person hides it from the agent. */
  private?: boolean;
  /** The cursor after its last byte. */
  head: Bytes;
  createdAt: Time;
  /** Once it ended. Absent when a signal ended it. */
  exitCode?: number | null;
  /** The whole command it runs. Absent for a shell. */
  command?: string | null;
  /** Why the agent asks for the command, in its words. */
  reason?: string | null;
  /** The folder it started in: its full path on the session's computer. */
  folder?: string | null;
  /** A shared command that the agent does not wait for, such as a dev server. */
  background?: boolean;
  /** The person asked it to stop, and it still runs. */
  stopping?: boolean;
  /** It is private, and the agent got the `result` of the last `share`. */
  shared?: boolean;
  /**
   * Only a record: the agent's own tools ran the command, or the engine restarted since. It has no output, and takes
   * only `rename`, `restore` and `closeTerminal`.
   */
  record?: boolean;
  /** Why the agent ran it with its own tools and not here. */
  bypass?: string | null;
  /** The same as a code, such as `agent_own_shell`. Only from a server with the `commandHistory` feature. */
  bypassCode?: string | null;
  /**
   * How many times the agent typed in it. `listAgentInputs` has the text. Only from a server with the
   * `commandHistory` feature.
   */
  agentInputs?: number;
  /**
   * Whether the person's own shell waits at its prompt, with no program running in it. Only for a shell that runs, from
   * a server with the `terminalList` feature.
   *
   * Missing when the server cannot tell, as on Windows. Then never close the shell as an idle one: it can run
   * something, so ask the person first. On macOS, `true` can miss a job in the background, and everywhere it can miss
   * a loop of the shell's own commands.
   */
  idle?: boolean | null;
  /** When its process started. */
  startedAt?: Time | null;
  endedAt?: Time | null;
};

/** The answer that gives the terminal after the change. */
export type TerminalAnswer = {
  terminal: Terminal;
};

/** What to do to a shared command. A change its state does not allow gets `terminal_wrong_state`. */
export type TerminalChange = {
  kind: "run";
  command?: string | null;
  /** The text the person read. With another text by now, it does not run: `terminal_wrong_state`. */
  expected?: string | null;
  /** Hides it from the agent from the start. */
  private?: boolean;
} | {
  kind: "stop";
} | {
  kind: "take";
} | {
  kind: "return";
} | {
  kind: "share";
  /** The agent gets this text and nothing else, and the terminal stays private. */
  result?: string | null;
} | {
  kind: "hide";
} | {
  kind: "decline";
} | {
  kind: "rename";
  title: string;
} | {
  kind: "background";
  on: boolean;
} | {
  kind: "askAgain";
  command?: string | null;
} | {
  kind: "restore";
};

export type TerminalDriver = "person" | "agent" | (string & {});

/** `terminalExit`: the terminal ended, after its last output. The subscription ends too. */
export type TerminalExit = {
  terminal: string;
  /** `null` when a signal ended it, when it was closed, or when it never ran. */
  exitCode?: number | null;
};

export type TerminalKind = "shell" | "command" | (string & {});

/** `terminalOutput`: the next bytes, at most `limits.terminalOutputBytes`. Each push starts where the one before ended. */
export type TerminalOutput = {
  terminal: string;
  /** The cursor of the first byte in `data`. */
  at: Bytes;
  /** The bytes, in base64. A push can end inside a character. */
  data: string;
  /** The server no longer keeps some bytes between the app's cursor and `at`. Clear the screen first. */
  truncated?: boolean;
};

export type TerminalState = "awaitingUser" | "starting" | "running" | "completed" | "failed" | "interrupted" | "declined" | "cancelled" | "denied" | "lost" | (string & {});

/**
 * `terminalsChanged`: the first push carries `reset` and the first page of `listTerminals`. Later pushes carry the
 * terminals to add or replace, and `removed` ids. Output alone moves `head` and sends nothing.
 */
export type TerminalsChanged = {
  session: string;
  reset?: boolean;
  /** More pushes of the same change follow at once. */
  more?: boolean;
  terminals?: Terminal[];
  /** Closed, or a command that ended and is no longer among the last ones of the first page. */
  removed?: string[];
};

export type TextKind = "text" | "thinking" | (string & {});

/** A part of a text, in UTF-16 units. */
export type TextRange = {
  /** From 0. */
  start: number;
  length: number;
};

/** An RFC 3339 time in UTC, such as 2026-12-21T07:00:00Z. */
export type Time = string;

/** Where the branch stands against another branch. */
export type Tracking = {
  /** Such as `origin/main`. */
  name: string;
  /** Commits here that it lacks. */
  ahead: number;
  /** Commits it has that are not here. */
  behind: number;
};

/** A turn's state and, once it ends, its result (`getTurn`). */
export type Turn = {
  /** The id of the queued message the turn answers (`sendSessionMessage`'s `turn`). */
  id: string;
  state: TurnState;
  startedAt?: Time | null;
  endedAt?: Time | null;
  /** A finished turn's result. */
  result?: TurnResult | null;
};

/** What a finished turn gave: the agent's last answer in it, its usage and its cost. */
export type TurnResult = {
  /** One page of the answer. Long text comes in pages: see `nextOffset`. */
  text?: string | null;
  /** The whole answer's length, in UTF-16 units. A page never cuts a character in two. */
  textLength?: number | null;
  /** Call `getTurn` again with this `offset` for the next page. `null` on the last page. */
  nextOffset?: number | null;
  usage?: Usage | null;
  costUsd?: number | null;
};

export type TurnState = "queued" | "running" | "done" | "failed" | "interrupted" | (string & {});

/**
 * `uiRequest`: work that needs a screen and a person. One of the owner's Nexus apps that listed the feature gets it,
 * and answers with `answerUiRequest`.
 */
export type UiRequest = {
  /** The open prompt's `requestId`, when the work waits for a person. `browser`, `video` and `window` open no prompt. An app that connects while the request waits gets it with the same `id`. */
  id: string;
  /** The session whose agent asks. Absent: the request belongs to no session, such as a new app that wants to connect. */
  session?: string | null;
  feature: Feature;
  command: string;
  args?: unknown;
};

export type UndoAppActionArgs = {
  run: string;
  idempotencyKey: string;
};

export type UndoSessionActionArgs = {
  /** The session whose agent ran the action. */
  session: string;
  /** The run's id. */
  run: string;
  idempotencyKey: string;
};

export type UnwatchArgs = {
  sub: number;
};

/** Each absent field keeps what it has. The engine refuses the whole change or makes all of it. */
export type UpdateEngineSettingsArgs = {
  subsessions?: SubsessionsChange | null;
  worktrees?: WorktreesChange | null;
  hooks?: HookChange | null;
  localHistory?: boolean | null;
  idempotencyKey: string;
};

/** Work that ends with the engine. */
export type UpdateHold = {
  kind: UpdateHoldKind;
  /** The session it belongs to. Absent: it belongs to none, or this app cannot see that session. */
  session?: string | null;
  /** A command's text, what a subagent does, or the name of the agent that is installed. Absent: the session's own name says enough. */
  title?: string | null;
  /** The agent's task that this is: `changeTask` with `stop` ends it. */
  task?: string | null;
  /**
   * The terminal it runs in: `closeTerminal` ends it. For a `question`, the command that waits: `changeTerminal` runs
   * or declines it.
   */
  terminal?: string | null;
  /** Absent: nobody saw it start. */
  since?: Time | null;
};

export type UpdateHoldKind = "turn" | "question" | "command" | "terminal" | "subagent" | "wakeUp" | "tool" | "setup" | "agentInstall" | (string & {});

/** Each absent field keeps what it has. The engine refuses the whole change or makes all of it. */
export type UpdateProjectArgs = {
  project: string;
  /** Its name in the list. Its folder keeps its own. */
  name?: string | null;
  pinned?: boolean | null;
  archived?: boolean | null;
  /** As in [`ProjectSettings::setup`]. A blank one takes the script away. */
  setup?: string | null;
  /**
   * Makes the folder the person's own copy of this project of their organization, under the `cloudProjects` feature.
   * A blank one takes the folder out of its project.
   */
  cloud?: string | null;
  /** Only for a server with the `sharedMemory` feature. The notes there are stay where they are. */
  sharedMemory?: ProjectMemory | null;
  idempotencyKey: string;
};

/** Each absent field keeps what it has. The engine refuses the whole change or makes all of it. */
export type UpdateScheduleArgs = {
  schedule: string;
  /** `false` alone always works, also with a closed project and for a schedule that a newer Nexus wrote. */
  enabled?: boolean | null;
  project?: string | null;
  prompt?: string | null;
  when?: ScheduleTimes | null;
  /** A blank one gives the prompt's first line. */
  title?: string | null;
  /** Another agent does not keep the model and the effort: those were for the agent before it. */
  agent?: string | null;
  /** `default` gives the agent's own. */
  model?: string | null;
  /** `default` gives the model's own. */
  effort?: string | null;
  mode?: string | null;
  provider?: string | null;
  worktree?: boolean | null;
  /** A blank one takes it away. */
  repo?: string | null;
  runsPerDay?: number | null;
  catchUp?: boolean | null;
  overlap?: ScheduleOverlap | null;
  /** `0` takes the limit away. */
  timeoutMinutes?: number | null;
  idempotencyKey: string;
};

export type UpdateSessionArgs = {
  session: string;
  title?: string | null;
  archived?: boolean | null;
  /** Send this, `settled` and `snoozedUntil` only when the row has `listing`: an older server ignores them. */
  pinned?: boolean | null;
  /** `false` brings the session back, and the merge of a pull request does not settle it again. */
  settled?: boolean | null;
  /** A time in the past, such as `1970-01-01T00:00:00Z`, wakes the session. */
  snoozedUntil?: Time | null;
  /** Go on by itself when the plan's usage limit resets, or not. `true` needs a row whose `limited` has `resetsAt`. */
  continueAtReset?: boolean | null;
  /** Empty: no name. Send this only when the row has `name`: an older server ignores it. */
  name?: string | null;
  idempotencyKey: string;
};

export type UploadAttachmentAnswer = {
  /** The attachment's id for `sendSessionMessage` or `createSession`, after the last chunk. */
  attachment?: string | null;
};

export type UploadAttachmentArgs = {
  /** The session the message goes to. Absent: for a session that does not exist yet (`createSession`). */
  session?: string | null;
  /** The app's name for this upload: the same on each chunk. */
  upload: string;
  name: string;
  mediaType: string;
  /** The chunk's bytes, in base64. At most 512 KiB before encoding. */
  data: string;
  /** The last chunk. */
  done: boolean;
  idempotencyKey: string;
};

/** The tokens a turn used. */
export type Usage = {
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
};

/** A wake-up that a session's agent set for itself. */
export type Wake = {
  at: Time;
  setAt: Time;
  /** Why, in the agent's words. Empty: it gave no reason. */
  reason: string;
};

export type WatchAgentsArgs = {
  /**
   * The machine whose agents these are, as in a session's `where.machine`. Gateway needs it. An engine has only the
   * agents of its own computer, and takes none.
   */
  machine?: string | null;
};

/** The answer to every `watch…` call: the new subscription's number. */
export type WatchAnswer = {
  sub: number;
};

/** Who asked for what, beside the setting for every session. */
export type WatchAsked = {
  /** The agent asked to be told of every change. */
  byAgent: boolean;
  /** The person asked for this session, whatever the setting is. */
  byPerson: boolean;
  /** The agent is told by itself when there is something to fix. */
  tellsAgent: boolean;
};

export type WatchChange = {
  kind: "person";
  on: boolean;
} | {
  kind: "stopAgent";
} | {
  kind: "tellAgent";
  on: boolean;
} | {
  kind: "seen";
};

export type WatchSessionAnswer = {
  sub: number;
  /** The session's last stored `seq` when the watch began. */
  head: Seq;
};

export type WatchSessionArgs = {
  session: string;
  /** The last `seq` the app has, or 0 for none. Above the session's last `seq`: `seq_ahead`. */
  after?: Seq;
};

export type WatchSessionChangesArgs = {
  session: string;
  against: Against;
  /** As in `getSessionChanges`. */
  repo?: string | null;
};

/** Which rows a list or a watch covers. Every filter is optional. */
export type WatchSessionsArgs = {
  project?: string | null;
  /** Only rows in these states. */
  state?: SessionState[];
  /** `true`: only archived rows. `false`: only rows not archived. Absent: both. */
  archived?: boolean | null;
  /** Each row has its `details`. Only for a server with the `sessionDetails` feature, or in a list with `within`. */
  details?: boolean;
  /**
   * Only this session and every one below it, each with its `parent`. Only for a server with the `nestedSessions`
   * feature.
   */
  within?: string | null;
};

export type WatchTerminalAnswer = {
  sub: number;
  /** The cursor after the terminal's last byte when the watch began. */
  head: Bytes;
};

export type WatchTerminalArgs = {
  session: string;
  terminal: string;
  /** The cursor after the last byte the app has, or 0 for none. Past the last byte: `invalid_request`. */
  after?: Bytes;
};

/** A session's pull requests, as the server read them last. */
export type WatchedPullRequests = {
  session: string;
  /** The latest first. */
  pullRequests: PullRequestFacts[];
  /** The URL of the one to show: the one that most needs the person. */
  shown?: string | null;
  /** Absent: not read yet. */
  readAt?: Time | null;
  /** Why the last read failed, for the person. The facts are from the read before. */
  problem?: string | null;
  /** The server reads them again and again, and pushes what changes. */
  watching: boolean;
  /** Something is there to fix, and nobody took it: neither the agent, nor the person with `seen`. */
  needsYou: boolean;
  asked: WatchAsked;
};

export type WhoamiAnswer = {
  person: Person;
  org?: Org | null;
};

export type WorkIgnored = "off" | "limit" | (string & {});

export type WorktreeChange = "move" | "remove" | (string & {});

/** The worktrees that go away by themselves. One with work that is nowhere else always stays. */
export type WorktreeCleanup = {
  /** After the session's pull request merged. */
  merged: boolean;
  /** After the session was archived. */
  archived: boolean;
  /** After this many days with no activity. Absent: never. */
  idleDays?: number | null;
};

export type WorktreeFolder = {
  path: string;
  /** The person chose it. False: it is the default. */
  chosen: boolean;
};

export type WorktreeSettings = {
  /** Where the worktrees of new sessions go. Older worktrees stay where they are. */
  folder: WorktreeFolder;
  /** The same, for a session that reviews a pull request. */
  reviews: WorktreeFolder;
  /** What the names of new branches start with. It can be empty. */
  branchPrefix: string;
  cleanup: WorktreeCleanup;
};

/** As in [`WorktreeSettings`]. */
export type WorktreesChange = {
  /** A full path. A blank one is the default folder. */
  folder?: string | null;
  /** A full path. A blank one is the default folder. */
  reviews?: string | null;
  branchPrefix?: string | null;
  cleanup?: CleanupChange | null;
};

export type WriteSessionFileAnswer = {
  /** The new content's hash: the next write's `baseSha256`. */
  sha256: string;
  size: Bytes;
};

export type WriteSessionFileArgs = {
  session: string;
  path: string;
  /** The whole new content, at most `limits.fileBytes` before encoding. */
  content: string;
  encoding: Encoding;
  baseSha256: BaseHash;
  idempotencyKey: string;
};

/**
 * Writes the file that `uploadAttachment` took. It is for a file over `limits.fileBytes`, which `writeSessionFile`
 * refuses.
 */
export type WriteSessionUploadArgs = {
  session: string;
  path: string;
  /** The id that `uploadAttachment` answered, for an upload to this same session. A write that worked uses it up. */
  attachment: string;
  baseSha256: BaseHash;
  idempotencyKey: string;
};

export type WriteTerminalArgs = {
  session: string;
  terminal: string;
  /** The keys, in base64. At most `limits.terminalWriteBytes` before encoding. */
  data: string;
  idempotencyKey: string;
};

/** Each operation's arguments and answer, by name. */
export interface Operations {

  ping: { args: Empty; answer: PingAnswer };

  refreshAuth: { args: RefreshAuthArgs; answer: RefreshAuthAnswer };

  unwatch: { args: UnwatchArgs; answer: Empty };

  whoami: { args: Empty; answer: WhoamiAnswer };

  listOrgs: { args: Empty; answer: ListOrgsAnswer };

  listProjects: { args: ListProjectsArgs; answer: ListProjectsAnswer };

  watchProjects: { args: Empty; answer: WatchAnswer };

  cloneProject: { args: CloneProjectArgs; answer: CloneProjectAnswer };

  cloneCloudProject: { args: CloneCloudProjectArgs; answer: CloneProjectAnswer };

  addProject: { args: AddProjectArgs; answer: ProjectAnswer };

  listFolders: { args: ListFoldersArgs; answer: ListFoldersAnswer };

  getProjectSettings: { args: GetProjectSettingsArgs; answer: ProjectSettings };

  updateProject: { args: UpdateProjectArgs; answer: ProjectSettings };

  searchProjectFiles: { args: SearchProjectFilesArgs; answer: SearchProjectFilesAnswer };

  removeProject: { args: RemoveProjectArgs; answer: Empty };

  ownSessionWorktrees: { args: OwnSessionWorktreesArgs; answer: OwnSessionWorktreesAnswer };

  getEngineSettings: { args: Empty; answer: EngineSettings };

  updateEngineSettings: { args: UpdateEngineSettingsArgs; answer: EngineSettings };

  watchEngineUpdate: { args: Empty; answer: WatchAnswer };

  listMcpServers: { args: Empty; answer: McpServers };

  changeMcpServer: { args: ChangeMcpServerArgs; answer: McpServers };

  listSchedules: { args: Empty; answer: ListSchedulesAnswer };

  watchSchedules: { args: Empty; answer: WatchAnswer };

  getSchedule: { args: GetScheduleArgs; answer: GetScheduleAnswer };

  addSchedule: { args: AddScheduleArgs; answer: ScheduleAnswer };

  updateSchedule: { args: UpdateScheduleArgs; answer: ScheduleAnswer };

  deleteSchedule: { args: ScheduleCommandArgs; answer: Empty };

  runSchedule: { args: ScheduleCommandArgs; answer: RowAnswer };

  setScheduleWebhook: { args: SetScheduleWebhookArgs; answer: SetScheduleWebhookAnswer };

  watchSharedMemory: { args: Empty; answer: WatchAnswer };

  setSharedMemory: { args: SetSharedMemoryArgs; answer: Empty };

  listNotes: { args: ListNotesArgs; answer: ListNotesAnswer };

  getNote: { args: GetNoteArgs; answer: NoteAnswer };

  listNoteRepositories: { args: Empty; answer: ListNoteRepositoriesAnswer };

  readNotesForCloud: { args: ReadNotesForCloudArgs; answer: CloudNotes };

  addNote: { args: AddNoteArgs; answer: NoteSaved };

  changeNote: { args: ChangeNoteArgs; answer: NoteSaved };

  deleteNotes: { args: DeleteNotesArgs; answer: Empty };

  clearNotes: { args: ClearNotesArgs; answer: Empty };

  moveNotes: { args: MoveNotesArgs; answer: NoteCount };

  importNotes: { args: ImportNotesArgs; answer: NoteCount };

  exportNotes: { args: ExportNotesArgs; answer: NoteCount };

  watchAccount: { args: Empty; answer: WatchAnswer };

  watchMachines: { args: Empty; answer: WatchAnswer };

  changeMachine: { args: ChangeMachineArgs; answer: MachineAnswer };

  watchAgents: { args: WatchAgentsArgs; answer: WatchAnswer };

  checkAgents: { args: CheckAgentsArgs; answer: Empty };

  signInAgent: { args: SignInAgentArgs; answer: SignInAgentAnswer };

  continueAgentSignIn: { args: ContinueAgentSignInArgs; answer: Empty };

  changeAgent: { args: ChangeAgentArgs; answer: Empty };

  listCustomAgents: { args: Empty; answer: ListCustomAgentsAnswer };

  reviewCustomAgent: { args: ReviewCustomAgentArgs; answer: ReviewCustomAgentAnswer };

  approveCustomAgent: { args: ApproveCustomAgentArgs; answer: ApproveCustomAgentAnswer };

  declineCustomAgent: { args: DeclineCustomAgentArgs; answer: Empty };

  revokeCustomAgent: { args: RevokeCustomAgentArgs; answer: Empty };

  startCustomAgent: { args: StartCustomAgentArgs; answer: StartCustomAgentAnswer };

  installAgent: { args: InstallAgentArgs; answer: InstallAgentAnswer };

  cancelAgentInstall: { args: CancelAgentInstallArgs; answer: Empty };

  listSessions: { args: ListSessionsArgs; answer: ListSessionsAnswer };

  listSessionDirectory: { args: Empty; answer: SessionDirectory };

  watchSessions: { args: WatchSessionsArgs; answer: WatchAnswer };

  getSession: { args: SessionArgs; answer: GetSessionAnswer };

  listSessionEvents: { args: ListSessionEventsArgs; answer: ListSessionEventsAnswer };

  watchSession: { args: WatchSessionArgs; answer: WatchSessionAnswer };

  getTurn: { args: GetTurnArgs; answer: Turn };

  listSessionTools: { args: ListSessionToolsArgs; answer: ListSessionToolsAnswer };

  listModels: { args: Empty; answer: ListModelsAnswer };

  sendSessionMessage: { args: SendSessionMessageArgs; answer: SendSessionMessageAnswer };

  changeQueuedMessage: { args: ChangeQueuedMessageArgs; answer: Empty };

  answerSessionPrompt: { args: AnswerSessionPromptArgs; answer: Empty };

  interruptSession: { args: SessionCommandArgs; answer: Empty };

  configureSession: { args: ConfigureSessionArgs; answer: RowAnswer };

  rewindSession: { args: RewindSessionArgs; answer: Empty };

  addSessionCard: { args: AddSessionCardArgs; answer: Empty };

  uploadAttachment: { args: UploadAttachmentArgs; answer: UploadAttachmentAnswer };

  resolveSessionStart: { args: StartIntent; answer: ResolveSessionStartAnswer };

  createSession: { args: CreateSessionArgs; answer: CreateSessionAnswer };

  stopSession: { args: StopSessionArgs; answer: Empty };

  updateSession: { args: UpdateSessionArgs; answer: RowAnswer };

  deleteSession: { args: DeleteSessionArgs; answer: DeleteSessionAnswer };

  cancelSessionStart: { args: CancelSessionStartArgs; answer: Empty };

  startFromSession: { args: StartFromSessionArgs; answer: RowAnswer };

  finishSession: { args: FinishSessionArgs; answer: FinishSessionAnswer };

  answerSessionRequest: { args: AnswerSessionRequestArgs; answer: Empty };

  undoSessionAction: { args: UndoSessionActionArgs; answer: Empty };

  changeTask: { args: ChangeTaskArgs; answer: ChangeTaskAnswer };

  readTaskOutput: { args: ReadTaskOutputArgs; answer: ReadTaskOutputAnswer };

  compactSession: { args: CompactSessionArgs; answer: Empty };

  getSessionConnection: { args: SessionArgs; answer: GetSessionConnectionAnswer };

  stopSessionSetup: { args: SessionCommandArgs; answer: Empty };

  restoreSessionFiles: { args: RestoreSessionFilesArgs; answer: RestoreSessionFilesAnswer };

  rewindSessionWithFiles: { args: RewindSessionWithFilesArgs; answer: RewindSessionWithFilesAnswer };

  changeSessionWorktree: { args: ChangeSessionWorktreeArgs; answer: RowAnswer };

  listAppActions: { args: Empty; answer: ListAppActionsAnswer };

  runAppAction: { args: RunAppActionArgs; answer: RunAppActionAnswer };

  undoAppAction: { args: UndoAppActionArgs; answer: Empty };

  answerUiRequest: { args: AnswerUiRequestArgs; answer: Empty };

  signInEngine: { args: SignInEngineArgs; answer: SignInAnswer };

  signOutEngine: { args: Empty; answer: SignInAnswer };

  startFreshStore: { args: Empty; answer: Empty };

  listSessionFiles: { args: ListSessionFilesArgs; answer: ListSessionFilesAnswer };

  searchSessionFiles: { args: SearchSessionFilesArgs; answer: SearchSessionFilesAnswer };

  readSessionFile: { args: ReadSessionFileArgs; answer: ReadSessionFileAnswer };

  writeSessionFile: { args: WriteSessionFileArgs; answer: WriteSessionFileAnswer };

  deleteSessionFile: { args: DeleteSessionFileArgs; answer: Empty };

  readSessionOutput: { args: ReadSessionOutputArgs; answer: ReadSessionFileAnswer };

  getSessionChanges: { args: GetSessionChangesArgs; answer: GetSessionChangesAnswer };

  getSessionDiff: { args: GetSessionDiffArgs; answer: GetSessionDiffAnswer };

  listSessionDiffs: { args: ListSessionDiffsArgs; answer: ListSessionDiffsAnswer };

  watchSessionChanges: { args: WatchSessionChangesArgs; answer: WatchAnswer };

  getSessionGit: { args: GetSessionGitArgs; answer: SessionGit };

  runSessionGit: { args: RunSessionGitArgs; answer: SessionGit };

  openSessionPullRequest: { args: OpenSessionPullRequestArgs; answer: OpenSessionPullRequestAnswer };

  writeSessionUpload: { args: WriteSessionUploadArgs; answer: WriteSessionFileAnswer };

  getSessionPullRequests: { args: SessionArgs; answer: SessionPullRequests };

  changeSessionPullRequests: { args: ChangeSessionPullRequestsArgs; answer: SessionPullRequests };

  getPullRequest: { args: GetPullRequestArgs; answer: PullRequestPage };

  changePullRequest: { args: ChangePullRequestArgs; answer: Empty };

  mergePullRequest: { args: MergePullRequestArgs; answer: Empty };

  watchPullRequests: { args: Empty; answer: WatchAnswer };

  changePullRequestWatch: { args: ChangePullRequestWatchArgs; answer: WatchedPullRequests };

  getGitIdentity: { args: GetSessionGitArgs; answer: GitIdentity };

  setGitIdentity: { args: SetGitIdentityArgs; answer: Empty };

  draftSessionText: { args: DraftSessionTextArgs; answer: DraftSessionTextAnswer };

  getProjectCommands: { args: GetProjectCommandsArgs; answer: ProjectCommands };

  setProjectCommands: { args: SetProjectCommandsArgs; answer: ProjectCommands };

  listTerminals: { args: ListTerminalsArgs; answer: ListTerminalsAnswer };

  openTerminal: { args: OpenTerminalArgs; answer: TerminalAnswer };

  watchTerminals: { args: SessionArgs; answer: WatchAnswer };

  watchTerminal: { args: WatchTerminalArgs; answer: WatchTerminalAnswer };

  writeTerminal: { args: WriteTerminalArgs; answer: Empty };

  resizeTerminal: { args: ResizeTerminalArgs; answer: Empty };

  closeTerminal: { args: CloseTerminalArgs; answer: Empty };

  changeTerminal: { args: ChangeTerminalArgs; answer: TerminalAnswer };

  listAgentInputs: { args: ListAgentInputsArgs; answer: ListAgentInputsAnswer };

}

export type OperationName = keyof Operations;

/** The operation table: level, scope, servers, feature, whether it needs idempotencyKey, and its pushes. */
export const OPERATIONS = [
  {
    "name": "ping",
    "level": "stable",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "refreshAuth",
    "level": "stable",
    "scope": null,
    "servers": [
      "gateway"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "unwatch",
    "level": "stable",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "whoami",
    "level": "stable",
    "scope": null,
    "servers": [
      "gateway"
    ],
    "feature": "account",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listOrgs",
    "level": "stable",
    "scope": "org.read",
    "servers": [
      "gateway"
    ],
    "feature": "account",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listProjects",
    "level": "stable",
    "scope": "projects.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchProjects",
    "level": "beta",
    "scope": "projects.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "projects",
    "idempotencyKey": false,
    "pushes": [
      "projectsChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "cloneProject",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "projects",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "cloneCloudProject",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "cloudClones",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "addProject",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": null,
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listFolders",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "folders",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "getProjectSettings",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "projectSettings",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "updateProject",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "projectSettings",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "searchProjectFiles",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "projectFiles",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "removeProject",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "projectSettings",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "ownSessionWorktrees",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "ownWorktrees",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "getEngineSettings",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "engineSettings",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "updateEngineSettings",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "engineSettings",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "watchEngineUpdate",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "engineUpdate",
    "idempotencyKey": false,
    "pushes": [
      "engineUpdateChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "listMcpServers",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "mcpServers",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "changeMcpServer",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "mcpServers",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listSchedules",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchSchedules",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": false,
    "pushes": [
      "schedulesChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "getSchedule",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "addSchedule",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "updateSchedule",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "deleteSchedule",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "runSchedule",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "setScheduleWebhook",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "schedules",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchSharedMemory",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": false,
    "pushes": [
      "sharedMemoryChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "setSharedMemory",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "getNote",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listNoteRepositories",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "readNotesForCloud",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "addNote",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeNote",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "deleteNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "clearNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "moveNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "importNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "exportNotes",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sharedMemory",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "watchAccount",
    "level": "beta",
    "scope": "org.read",
    "servers": [
      "gateway"
    ],
    "feature": "account",
    "idempotencyKey": false,
    "pushes": [
      "accountChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "watchMachines",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway"
    ],
    "feature": "machines",
    "idempotencyKey": false,
    "pushes": [
      "machinesChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "changeMachine",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway"
    ],
    "feature": "machines",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "watchAgents",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agents",
    "idempotencyKey": false,
    "pushes": [
      "agentsChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "checkAgents",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agents",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "signInAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentAccounts",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "continueAgentSignIn",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentAccounts",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentAccounts",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listCustomAgents",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "reviewCustomAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "approveCustomAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "declineCustomAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "revokeCustomAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "startCustomAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "customAgents",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "installAgent",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "agentInstalls",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "cancelAgentInstall",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "agentInstalls",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listSessions",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listSessionDirectory",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "sessionDirectory",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchSessions",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": [
      "sessionsChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "getSession",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listSessionEvents",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchSession",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": [
      "sessionEvents",
      "sessionLive",
      "sessionDelta",
      "sessionQueue",
      "sessionRequests",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "getTurn",
    "level": "stable",
    "scope": "sessions.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listSessionTools",
    "level": "beta",
    "scope": "sessions.read",
    "servers": [
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listModels",
    "level": "stable",
    "scope": "models.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "sendSessionMessage",
    "level": "stable",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeQueuedMessage",
    "level": "beta",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "answerSessionPrompt",
    "level": "stable",
    "scope": "sessions.decide",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "interruptSession",
    "level": "stable",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "configureSession",
    "level": "beta",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "rewindSession",
    "level": "beta",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "addSessionCard",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessionCards",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "uploadAttachment",
    "level": "beta",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "resolveSessionStart",
    "level": "stable",
    "scope": "sessions.start",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "createSession",
    "level": "stable",
    "scope": "sessions.start",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "stopSession",
    "level": "stable",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "updateSession",
    "level": "stable",
    "scope": "sessions.steer",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "deleteSession",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "cancelSessionStart",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway"
    ],
    "feature": "cancelStart",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "startFromSession",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "relatedSessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "finishSession",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "relatedSessions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "answerSessionRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessionRequests",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "undoSessionAction",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "sessionRequests",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeTask",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "readTaskOutput",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "compactSession",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "getSessionConnection",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "stopSessionSetup",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "restoreSessionFiles",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "rewindSessionWithFiles",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "rewindFiles",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeSessionWorktree",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "agentWork",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listAppActions",
    "level": "beta",
    "scope": "actions.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "actions",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "runAppAction",
    "level": "beta",
    "scope": "actions.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "actions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "undoAppAction",
    "level": "beta",
    "scope": "actions.use",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "actions",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "answerUiRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "signInEngine",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": null,
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "signOutEngine",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "keepSignIn",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "startFreshStore",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "freshStore",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listSessionFiles",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "searchSessionFiles",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "readSessionFile",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "writeSessionFile",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "deleteSessionFile",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "deleteFile",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "readSessionOutput",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "fullWorkspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "getSessionChanges",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "getSessionDiff",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "listSessionDiffs",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "fullWorkspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "watchSessionChanges",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": [
      "sessionChanges",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "getSessionGit",
    "level": "beta",
    "scope": "workspace.read",
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "runSessionGit",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspace",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "openSessionPullRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "fullWorkspace",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "writeSessionUpload",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspaceExtras",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "getSessionPullRequests",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspaceExtras",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "changeSessionPullRequests",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspaceExtras",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "getPullRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "pullRequests",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "changePullRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "pullRequests",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "mergePullRequest",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "pullRequests",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "watchPullRequests",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "pullRequestWatch",
    "idempotencyKey": false,
    "pushes": [
      "pullRequestsChanged",
      "pullRequestNews",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "changePullRequestWatch",
    "level": "internal",
    "scope": null,
    "servers": [
      "engine"
    ],
    "feature": "pullRequestWatch",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "getGitIdentity",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "gitSetup",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "setGitIdentity",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "gitSetup",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "draftSessionText",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "gitSetup",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "getProjectCommands",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspaceExtras",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "setProjectCommands",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "workspaceExtras",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listTerminals",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": false,
    "pushes": []
  },
  {
    "name": "openTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "watchTerminals",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminalList",
    "idempotencyKey": false,
    "pushes": [
      "terminalsChanged",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "watchTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": false,
    "pushes": [
      "terminalOutput",
      "terminalExit",
      "lagged",
      "subscriptionEnded"
    ]
  },
  {
    "name": "writeTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "resizeTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "closeTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "changeTerminal",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "terminals",
    "idempotencyKey": true,
    "pushes": []
  },
  {
    "name": "listAgentInputs",
    "level": "internal",
    "scope": null,
    "servers": [
      "gateway",
      "engine"
    ],
    "feature": "commandHistory",
    "idempotencyKey": false,
    "pushes": []
  }
] as const;

/** Each push's payload, by event name. */
export interface Pushes {

  sessionEvents: SessionEvents;

  sessionLive: SessionLive;

  sessionDelta: SessionDelta;

  sessionQueue: SessionQueue;

  sessionRequests: SessionRequests;

  lagged: Lagged;

  subscriptionEnded: SubscriptionEnded;

  sessionsChanged: SessionsChanged;

  projectsChanged: ProjectsChanged;

  terminalsChanged: TerminalsChanged;

  pullRequestsChanged: PullRequestsChanged;

  pullRequestNews: PullRequestNews;

  schedulesChanged: SchedulesChanged;

  accountChanged: AccountChanged;

  machinesChanged: MachinesChanged;

  engineUpdateChanged: EngineUpdateChanged;

  agentsChanged: AgentsChanged;

  sharedMemoryChanged: SharedMemoryChanged;

  sessionChanges: SessionChanges;

  terminalOutput: TerminalOutput;

  terminalExit: TerminalExit;

  uiRequest: UiRequest;

}

export type PushName = keyof Pushes;

/** The error codes the spec names, with their type. A server may send others. */
export const ERROR_CODES = [
  {
    "code": "protocol_unsupported",
    "type": "invalid_request_error",
    "meaning": "The server does not speak this version. Its hello follows under `nexus.hello`."
  },
  {
    "code": "seq_ahead",
    "type": "invalid_request_error",
    "meaning": "`after` is past the session's last event."
  },
  {
    "code": "subscription_limit",
    "type": "rate_limit_error",
    "meaning": "The connection has too many subscriptions."
  },
  {
    "code": "prompt_not_open",
    "type": "invalid_request_error",
    "meaning": "The prompt already has an answer, or it closed."
  },
  {
    "code": "turn_not_found",
    "type": "not_found",
    "meaning": "No such turn in the session."
  },
  {
    "code": "ui_unavailable",
    "type": "server_error",
    "meaning": "No app can take the request, and the engine has no fallback."
  },
  {
    "code": "feature_required",
    "type": "permission_error",
    "meaning": "Only the owner's Nexus app that offers the prompt's feature may answer it."
  },
  {
    "code": "start_refused",
    "type": "invalid_request_error",
    "meaning": "The caller may not use this value for a new session. `param` names the field."
  },
  {
    "code": "clone_failed",
    "type": "invalid_request_error",
    "meaning": "The repository could not be cloned. The message has git's reason."
  },
  {
    "code": "sign_in_running",
    "type": "invalid_request_error",
    "meaning": "A sign-in of this agent runs already. Cancel it first."
  },
  {
    "code": "sign_in_not_open",
    "type": "invalid_request_error",
    "meaning": "The agent's sign-in is over."
  },
  {
    "code": "install_running",
    "type": "invalid_request_error",
    "meaning": "An agent is being installed or updated already. One goes at a time."
  },
  {
    "code": "install_not_running",
    "type": "invalid_request_error",
    "meaning": "The install or update is over."
  },
  {
    "code": "install_failed",
    "type": "server_error",
    "meaning": "The agent's installer failed. The message has its reason."
  },
  {
    "code": "agent_in_use",
    "type": "invalid_request_error",
    "meaning": "A session runs a turn on the agent, so it is not replaced now."
  },
  {
    "code": "password_needed",
    "type": "permission_error",
    "meaning": "The installer needs an administrator's password. The person runs its command themself."
  },
  {
    "code": "no_reset_left",
    "type": "invalid_request_error",
    "meaning": "The account has no reset to use."
  },
  {
    "code": "name_taken",
    "type": "invalid_request_error",
    "meaning": "Another session has this name."
  },
  {
    "code": "engine_signed_out",
    "type": "authentication_error",
    "meaning": "The local engine has no sign-in."
  },
  {
    "code": "store_unreadable",
    "type": "server_error",
    "meaning": "The engine's store of saved sign-ins and keys does not open. Nothing changed. `startFreshStore` starts a new one."
  },
  {
    "code": "other_gateway",
    "type": "invalid_request_error",
    "meaning": "The local engine was started for another Gateway. Nothing changed."
  },
  {
    "code": "access_revoked",
    "type": "permission_error",
    "meaning": "The person lost access to the session, or remote control went off. It ends a subscription."
  },
  {
    "code": "session_deleted",
    "type": "not_found",
    "meaning": "The session was deleted. It ends a subscription."
  },
  {
    "code": "path_outside_session",
    "type": "invalid_request_error",
    "meaning": "The path leaves the session's folder."
  },
  {
    "code": "path_protected",
    "type": "invalid_request_error",
    "meaning": "The path is inside `.git`."
  },
  {
    "code": "path_private",
    "type": "permission_error",
    "meaning": "The file is git-ignored, or the folder has no git repository. Only the owner reads such files."
  },
  {
    "code": "file_not_found",
    "type": "not_found",
    "meaning": "No such file or folder in the session."
  },
  {
    "code": "file_changed",
    "type": "invalid_request_error",
    "meaning": "The file changed after the app read it."
  },
  {
    "code": "file_too_large",
    "type": "invalid_request_error",
    "meaning": "The write is over the limit."
  },
  {
    "code": "diff_too_large",
    "type": "invalid_request_error",
    "meaning": "The diff is over the limit. The answer still carries its line counts, as `nexus.added` and `nexus.removed`."
  },
  {
    "code": "git_failed",
    "type": "invalid_request_error",
    "meaning": "Git refused the action. `nexus.output` holds its message."
  },
  {
    "code": "pull_request_not_found",
    "type": "not_found",
    "meaning": "No such pull request is linked to the session."
  },
  {
    "code": "pull_request_changed",
    "type": "invalid_request_error",
    "meaning": "The pull request changed after the app read it. Show it again before a merge."
  },
  {
    "code": "merge_blocked",
    "type": "invalid_request_error",
    "meaning": "The pull request cannot merge now. The message says why."
  },
  {
    "code": "code_host_failed",
    "type": "invalid_request_error",
    "meaning": "The code host did not do this. `nexus.reason` is `notInstalled`, `signedOut`, `timeout`, `unsupported`, `refused` or `failed`."
  },
  {
    "code": "draft_failed",
    "type": "server_error",
    "meaning": "The model wrote no text. The message says why, for the person."
  },
  {
    "code": "other_app_running",
    "type": "invalid_request_error",
    "meaning": "The other app, or its background service, still runs. Nothing changed. Close it, then call again."
  },
  {
    "code": "watch_elsewhere",
    "type": "invalid_request_error",
    "meaning": "Another app on that computer runs the watch of the pull requests. Change it there."
  },
  {
    "code": "terminal_not_found",
    "type": "not_found",
    "meaning": "No such terminal in the session."
  },
  {
    "code": "terminal_limit",
    "type": "rate_limit_error",
    "meaning": "The session has too many open terminals. Close one first."
  },
  {
    "code": "terminal_wrong_state",
    "type": "invalid_request_error",
    "meaning": "The terminal's state does not allow this, such as keys after it ended."
  },
  {
    "code": "owner_only",
    "type": "permission_error",
    "meaning": "Only the session's owner may do this."
  },
  {
    "code": "invalid_token",
    "type": "authentication_error",
    "meaning": "The hello's token is not valid. The server closes with code 1008."
  },
  {
    "code": "unknown_call",
    "type": "invalid_request_error",
    "meaning": "This server has no such operation."
  },
  {
    "code": "invalid_request",
    "type": "invalid_request_error",
    "meaning": "The arguments do not match the schema. `param` names the field."
  },
  {
    "code": "session_not_found",
    "type": "not_found",
    "meaning": "This server holds no such session."
  },
  {
    "code": "session_local",
    "type": "invalid_request_error",
    "meaning": "The session lives on a person's computer, and Gateway does not serve it: remote control does not include it."
  },
  {
    "code": "session_ended",
    "type": "invalid_request_error",
    "meaning": "The session stopped or failed. It takes no more commands."
  },
  {
    "code": "session_started",
    "type": "invalid_request_error",
    "meaning": "The session's agent has its first message, so there is no start left to end. Nothing changed."
  },
  {
    "code": "host_offline",
    "type": "server_error",
    "meaning": "Gateway cannot reach the session's machine now."
  },
  {
    "code": "computer_offline",
    "type": "invalid_request_error",
    "meaning": "The session's computer is offline, and this call does not wait for it."
  },
  {
    "code": "idempotency_key_required",
    "type": "invalid_request_error",
    "meaning": "This operation needs `idempotencyKey`."
  },
  {
    "code": "idempotency_key_reused",
    "type": "invalid_request_error",
    "meaning": "The key came before with other arguments."
  },
  {
    "code": "confirmation_required",
    "type": "permission_error",
    "meaning": "The action needs the person to confirm."
  },
  {
    "code": "shared_memory_off",
    "type": "invalid_request_error",
    "meaning": "Shared memory is off on this computer. Turn it on first."
  },
  {
    "code": "note_not_found",
    "type": "not_found",
    "meaning": "No such note in shared memory."
  },
  {
    "code": "note_changed",
    "type": "invalid_request_error",
    "meaning": "The note changed after the person saw it. What is there now follows under `nexus`."
  },
  {
    "code": "action_not_found",
    "type": "not_found",
    "meaning": "This server offers no such app action."
  },
  {
    "code": "custom_agent_not_found",
    "type": "not_found",
    "meaning": "The person has no such approved agent of their own."
  },
  {
    "code": "custom_agent_exists",
    "type": "invalid_request_error",
    "meaning": "An approved agent has this name or this command already."
  },
  {
    "code": "custom_agents_unavailable",
    "type": "invalid_request_error",
    "meaning": "The engine cannot run the person's own agents now. The message says why."
  },
  {
    "code": "review_changed",
    "type": "invalid_request_error",
    "meaning": "This is not the last review of the proposal, or the proposal changed after it. Review it again."
  },
  {
    "code": "policy_locked",
    "type": "permission_error",
    "meaning": "A managed policy holds this setting. The person cannot change it either."
  },
  {
    "code": "client_scope",
    "type": "permission_error",
    "meaning": "The token's scopes do not allow this operation."
  },
  {
    "code": "rate_limited",
    "type": "rate_limit_error",
    "meaning": "Too many calls. `nexus.retryAfterMs` says when to retry."
  }
] as const;

export type ErrorCode = (typeof ERROR_CODES)[number]["code"] | (string & {});
