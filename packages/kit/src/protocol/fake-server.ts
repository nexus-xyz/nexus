// An in-memory core protocol server with a fake clock and a fake engine, for tests. It is the twin of the Rust fake
// (crates/nexus-protocol-fake): both play every scenario in crates/nexus-protocol/conformance. It keeps no byte
// limit and does not merge waiting deltas: a queue fills by message count only.
import type { Json, JsonObject, Received, Setup, SetupSchedule, SetupSession, SetupStart, SetupTool, Target } from "./conformance";
import { changeAgentWork, readAgentWork } from "./fake-agent-work";
import { draftText, gitIdentity } from "./fake-git-setup";
import { ownWorktrees } from "./fake-own-worktrees";
import { FakeEngineSettings } from "./fake-engine-settings";
import { FakeAgents, ownComputer } from "./fake-agents";
import { FakeCustomAgents } from "./fake-custom-agents";
import { FakeCodeHost, watchPushes } from "./fake-pull-requests";
import { FakeCommands, FakeUploads, changePulls, pullsOf } from "./fake-extras";
import { FakeMachines } from "./fake-machines";
import { searchProjectFiles } from "./fake-project-files";
import { FakeProjects, projectsChange, type Told } from "./fake-projects";
import { FakeMcpServers } from "./fake-mcp-servers";
import { type Answer, Refusal } from "./fake-refusal";
import { FakeAsks } from "./fake-requests";
import { updateWaitsFor } from "./fake-engine-update";
import { FakeSchedules, schedulesChange } from "./fake-schedules";
import { refused, startOf } from "./fake-start";
import { changeQueue, goOn, isHeld, type ListWatch, listed, listPages, type QueuedMessage, listChange } from "./fake-sessions";
import { cloudNotesProblem, FakeSharedMemory, notesChange, type ToldNotes } from "./fake-shared-memory";
import { FakeTerminal, withoutHead } from "./fake-terminals";
import { type Ask, askOf, decode, FakeWorkspace, page, repoOf, total } from "./fake-workspace";
import { QUESTION_TOOL, questionsOf } from "./store/prompts";
import type { PromptQuestion } from "./types";

const START_MS = Date.UTC(2026, 11, 21, 7, 0, 0);
const HELLO_WITHIN_MS = 10_000;
/** The fake's queue per connection, in messages, when a scenario names none. */
const QUEUE = 1024;
/** The limits the fake applies: the example values, as the Rust fake's `Limits::default()`. */
const LIMITS = {
  frameBytes: 1 << 20,
  pingIntervalMs: 20_000,
  quietTimeoutMs: 45_000,
  reconnectBaseMs: 1_000,
  reconnectMaxMs: 30_000,
  callsPerMinute: 300,
  subscriptions: 200,
  turnWaitMs: 60_000,
  turnTextUnits: 100_000,
  tools: 200,
  fileBytes: 512 * 1024,
  diffBytes: 512 * 1024,
  folderEntries: 1_000,
  searchMatches: 200,
  changedFiles: 1_000,
  terminals: 16,
  terminalOutputBytes: 64 * 1024,
  terminalWriteBytes: 64 * 1024,
  terminalKeptBytes: 1 << 20,
};

/** The token of a person each session is shared with. A scenario names it, and the fake needs no value for it. */
const GUEST_TOKEN = "$var:guestToken";
/** The token of a third-party app that the owner allowed, with every scope. */
const APP_TOKEN = "$var:appToken";

/** The calls on a session that Gateway answers while the session's computer is offline. A new message waits there. */
const WITHOUT_COMPUTER = new Set(["getSession", "listSessionEvents", "watchSession", "getTurn", "sendSessionMessage"]);

/** The internal operations the fake offers: only the session's owner may call them, from a Nexus app. */
const INTERNAL = new Set([
  "answerUiRequest",
  "addProject",
  "cloneProject",
  "cloneCloudProject",
  "listFolders",
  "getProjectSettings",
  "searchProjectFiles",
  "updateProject",
  "removeProject",
  "ownSessionWorktrees",
  "getEngineSettings",
  "updateEngineSettings",
  "listMcpServers",
  "changeMcpServer",
  "listSchedules",
  "watchSchedules",
  "getSchedule",
  "addSchedule",
  "updateSchedule",
  "deleteSchedule",
  "runSchedule",
  "setScheduleWebhook",
  "signInEngine",
  "signOutEngine",
  "startFreshStore",
  "watchMachines",
  "changeMachine",
  "watchAgents",
  "checkAgents",
  "signInAgent",
  "continueAgentSignIn",
  "installAgent",
  "cancelAgentInstall",
  "changeAgent",
  "watchEngineUpdate",
  "watchSharedMemory",
  "listNotes",
  "getNote",
  "listNoteRepositories",
  "readNotesForCloud",
  "setSharedMemory",
  "addNote",
  "changeNote",
  "deleteNotes",
  "clearNotes",
  "moveNotes",
  "importNotes",
  "exportNotes",
  "deleteSession",
  "cancelSessionStart",
  "startFromSession",
  "finishSession",
  "addSessionCard",
  "answerSessionRequest",
  "undoSessionAction",
  "readSessionOutput",
  "writeSessionFile",
  "deleteSessionFile",
  "runSessionGit",
  "openSessionPullRequest",
  "writeSessionUpload",
  "getSessionPullRequests",
  "changeSessionPullRequests",
  "getPullRequest",
  "changePullRequest",
  "mergePullRequest",
  "watchPullRequests",
  "watchTerminals",
  "changePullRequestWatch",
  "getGitIdentity",
  "setGitIdentity",
  "draftSessionText",
  "getProjectCommands",
  "setProjectCommands",
  "changeTask",
  "readTaskOutput",
  "compactSession",
  "getSessionConnection",
  "stopSessionSetup",
  "restoreSessionFiles",
  "rewindSessionWithFiles",
  "changeSessionWorktree",
  "listTerminals",
  "openTerminal",
  "watchTerminal",
  "writeTerminal",
  "resizeTerminal",
  "closeTerminal",
  "changeTerminal",
  "listAgentInputs",
  "listCustomAgents",
  "reviewCustomAgent",
  "approveCustomAgent",
  "declineCustomAgent",
  "revokeCustomAgent",
  "startCustomAgent",
]);

/** The changes of the notes that agents share. */
const MEMORY_CHANGES = new Set([
  "setSharedMemory",
  "addNote",
  "changeNote",
  "deleteNotes",
  "clearNotes",
  "moveNotes",
  "importNotes",
  "exportNotes",
]);

/** The operations that change state: each needs idempotencyKey. */
const CHANGES_STATE = new Set([
  "cloneProject",
  "cloneCloudProject",
  "addProject",
  "changeMachine",
  "updateProject",
  "removeProject",
  "ownSessionWorktrees",
  "updateEngineSettings",
  "changeMcpServer",
  "addSchedule",
  "updateSchedule",
  "deleteSchedule",
  "runSchedule",
  "signInAgent",
  "continueAgentSignIn",
  "installAgent",
  "cancelAgentInstall",
  "changeAgent",
  "approveCustomAgent",
  "declineCustomAgent",
  "revokeCustomAgent",
  "startCustomAgent",
  ...MEMORY_CHANGES,
  "sendSessionMessage",
  "changeQueuedMessage",
  "answerSessionPrompt",
  "interruptSession",
  "configureSession",
  "rewindSession",
  "uploadAttachment",
  "createSession",
  "stopSession",
  "updateSession",
  "deleteSession",
  "cancelSessionStart",
  "startFromSession",
  "finishSession",
  "addSessionCard",
  "answerSessionRequest",
  "undoSessionAction",
  "runAppAction",
  "undoAppAction",
  "writeSessionFile",
  "deleteSessionFile",
  "runSessionGit",
  "openSessionPullRequest",
  "writeSessionUpload",
  "changeSessionPullRequests",
  "changePullRequest",
  "mergePullRequest",
  "changePullRequestWatch",
  "setGitIdentity",
  "setProjectCommands",
  "changeTask",
  "compactSession",
  "stopSessionSetup",
  "restoreSessionFiles",
  "rewindSessionWithFiles",
  "changeSessionWorktree",
  "openTerminal",
  "writeTerminal",
  "resizeTerminal",
  "closeTerminal",
  "changeTerminal",
]);

/** The refusals that are no first answer: the same call can go well later. */
const AGAIN = new Set(["invalid_request", "note_changed", "shared_memory_off"]);

/** The most ended commands in one page of `listTerminals`. */
const COMMANDS = 200;

/** The fields each operation the fake offers needs. */
const REQUIRED: Record<string, string[]> = {
  ping: [],
  unwatch: ["sub"],
  watchAccount: [],
  watchMachines: [],
  changeMachine: ["machine", "change"],
  watchAgents: [],
  checkAgents: [],
  signInAgent: ["agent"],
  continueAgentSignIn: ["signIn", "step"],
  installAgent: ["agent"],
  cancelAgentInstall: ["run"],
  changeAgent: ["agent", "change"],
  listCustomAgents: [],
  reviewCustomAgent: ["request"],
  approveCustomAgent: ["review"],
  declineCustomAgent: ["request"],
  revokeCustomAgent: ["agent"],
  startCustomAgent: ["agent", "project", "text"],
  watchEngineUpdate: [],
  watchSharedMemory: [],
  setSharedMemory: ["on"],
  listNotes: [],
  getNote: ["note"],
  listNoteRepositories: [],
  readNotesForCloud: [],
  addNote: ["text", "place"],
  changeNote: ["note", "version", "change"],
  deleteNotes: ["notes"],
  clearNotes: ["count"],
  moveNotes: ["repository", "folder"],
  importNotes: ["agent"],
  exportNotes: ["to"],
  listProjects: [],
  watchProjects: [],
  cloneProject: ["source"],
  cloneCloudProject: ["cloud"],
  addProject: ["folder"],
  listFolders: ["path"],
  getProjectSettings: ["project"],
  searchProjectFiles: ["project", "query", "by"],
  updateProject: ["project"],
  removeProject: ["project"],
  ownSessionWorktrees: ["otherData", "sessions"],
  getEngineSettings: [],
  updateEngineSettings: [],
  listMcpServers: [],
  changeMcpServer: [],
  listSchedules: [],
  watchSchedules: [],
  getSchedule: ["schedule"],
  addSchedule: ["project", "prompt", "when"],
  updateSchedule: ["schedule"],
  deleteSchedule: ["schedule"],
  runSchedule: ["schedule"],
  setScheduleWebhook: ["schedule", "on"],
  signInEngine: ["gateway", "token", "org"],
  signOutEngine: [],
  startFreshStore: [],
  listSessions: [],
  watchSessions: [],
  getSession: ["session"],
  listSessionEvents: ["session"],
  watchSession: ["session", "after"],
  getTurn: ["session", "turn"],
  sendSessionMessage: ["session", "text"],
  changeQueuedMessage: ["session", "message", "change"],
  interruptSession: ["session"],
  addSessionCard: ["session", "card"],
  answerSessionRequest: ["session", "request", "answer"],
  undoSessionAction: ["session", "run"],
  answerSessionPrompt: ["session", "requestId", "decision"],
  configureSession: ["session"],
  updateSession: ["session"],
  deleteSession: ["session"],
  cancelSessionStart: ["session"],
  startFromSession: ["session", "start"],
  finishSession: ["session", "how"],
  listSessionTools: ["session"],
  uploadAttachment: ["upload", "name", "mediaType", "data", "done"],
  resolveSessionStart: ["text"],
  createSession: ["text"],
  answerUiRequest: ["request"],
  listSessionFiles: ["session"],
  searchSessionFiles: ["session", "query", "by"],
  readSessionFile: ["session", "path"],
  deleteSessionFile: ["session", "path", "baseSha256"],
  writeSessionFile: ["session", "path", "content", "encoding", "baseSha256"],
  readSessionOutput: ["session", "path"],
  getSessionChanges: ["session", "against"],
  getSessionDiff: ["session", "path", "against"],
  listSessionDiffs: ["session", "against"],
  watchSessionChanges: ["session", "against"],
  getSessionGit: ["session"],
  runSessionGit: ["session", "action"],
  openSessionPullRequest: ["session", "title"],
  writeSessionUpload: ["session", "path", "attachment", "baseSha256"],
  getSessionPullRequests: ["session"],
  changeSessionPullRequests: ["session", "change"],
  getPullRequest: ["session"],
  changePullRequest: ["session", "url", "change"],
  mergePullRequest: ["session", "url", "head", "how", "method"],
  watchPullRequests: [],
  watchTerminals: ["session"],
  changePullRequestWatch: ["session", "change"],
  getGitIdentity: ["session"],
  setGitIdentity: ["name", "email"],
  draftSessionText: ["session", "kind"],
  getProjectCommands: [],
  setProjectCommands: ["commands"],
  changeTask: ["session", "change"],
  readTaskOutput: ["session", "task"],
  compactSession: ["session"],
  getSessionConnection: ["session"],
  stopSessionSetup: ["session"],
  restoreSessionFiles: ["session", "after"],
  rewindSessionWithFiles: ["session", "to", "after"],
  changeSessionWorktree: ["session", "change"],
  listTerminals: ["session"],
  openTerminal: ["session", "cols", "rows"],
  watchTerminal: ["session", "terminal"],
  writeTerminal: ["session", "terminal", "data"],
  resizeTerminal: ["session", "terminal", "cols", "rows"],
  closeTerminal: ["session", "terminal"],
  changeTerminal: ["session", "terminal", "change"],
  listAgentInputs: ["session", "terminal"],
};

/** A time as the wire writes one: RFC 3339 in UTC. */
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d*)?Z$/;

/** A session's name: the rule of `crates/nexus-session-types/src/session_name.rs`. */
const NAME = /^(?!t_)[A-Za-z0-9][A-Za-z0-9._-]{0,39}$/;

/** What a session set to continue gets when its plan's usage limit resets. */
const CONTINUE = "Continue where you left off.";

interface Turn {
  id: string;
  state: "queued" | "running" | "done" | "failed" | "interrupted";
  startedAt?: string;
  endedAt?: string;
  result?: JsonObject;
}

/** Why `answers` do not answer a prompt's questions, as `unfit_answers` in the nexus-protocol crate says it. */
function unfitAnswers(input: JsonObject | undefined, answers: Record<string, string[]>): string | undefined {
  const questions = (input?.questions ?? []) as JsonObject[];
  const names = questions.map((question) => question.id ?? question.question).filter((name) => typeof name === "string");
  const unknown = Object.keys(answers).find((name) => !names.includes(name));
  if (unknown !== undefined) return `The prompt has no question "${unknown}".`;
  if (names.length === 0) return "The prompt asks no question.";
  const left = names.find((name) => !answers[name]?.some((entry) => entry.trim() !== ""));
  return left === undefined ? undefined : `The question "${left}" has no answer.`;
}

/**
 * The ended turn whose failure an `error` event explains, as `Failure` in the nexus-protocol crate says it. The row then
 * has the reason too.
 */
function explains(session: Session, event: JsonObject): string | undefined {
  const { failure } = session;
  switch (event.kind) {
    case "turnEnd":
      session.failure = undefined;
      if (event.status === "error") {
        const error = typeof event.error === "string" && event.error.trim() !== "" ? event.error : undefined;
        session.failure = { turn: String(event.turnId), error };
      }
      return undefined;
    case "error": {
      session.failure = undefined;
      const text = String(event.text);
      if (!failure || (failure.error !== undefined && failure.error.trim() !== text.trim())) return undefined;
      session.row.lastTurn = { error: text, ...(session.row.lastTurn as JsonObject) };
      return failure.turn;
    }
    case "turnStart":
    case "user":
    case "text":
    case "thinking":
    case "tool":
      session.failure = undefined;
  }
  return undefined;
}

interface Prompt {
  requestId: string;
  kind: "approval" | "question" | "ui";
  summary: string;
  options: JsonObject[];
  /** The app feature a `ui` prompt waits for. */
  feature?: string;
  questions?: PromptQuestion[];
}

/** Whether a request waits for a person, so it is also an open prompt. An app does `browser`, `video` and `window` by itself. */
function opensPrompt({ feature }: JsonObject): boolean {
  return feature !== "browser" && feature !== "video" && feature !== "window";
}

/** The agents that take a person's message in the middle of a turn. */
const STEERS = new Set(["claude", "codex", "muse"]);

/** Turn `id`. A message that joined a turn has its own id, and the state of that turn. */
function turnOf(session: Session | undefined, id: string): Turn | undefined {
  const turn = session?.turns.get(session.joined.get(id) ?? id);
  return turn && { ...turn, id };
}

/** A tool that waits for an app. Its prompt, when it has one, has the same id. */
interface UiWait {
  session: string;
  /** The `uiRequest` payload. */
  request: JsonObject;
  deadline: number;
}

interface Session {
  row: JsonObject;
  events: JsonObject[];
  partials: Map<string, { text: string; kind?: string }>;
  prompts: Map<string, Prompt>;
  turns: Map<string, Turn>;
  running?: string;
  /** The messages that wait, in order. */
  queue: QueuedMessage[];
  /** The turn that each steered message joined, by the message's own turn id. */
  joined: Map<string, string>;
  /** A person sent a waiting message now: the queue goes on, however the turn ends. */
  now?: boolean;
  /** The turn that failed last, and the reason in its `turnEnd`, while its reason can still come. */
  failure?: { turn: string; error?: string };
  asks: FakeAsks;
  /** The last text of each turn, for its result. */
  lastText: Map<string, string>;
  workspace: FakeWorkspace;
  terminals: FakeTerminal[];
  tools: SetupTool[];
  /** Remote control does not include it: it stays on its computer. */
  notIncluded: boolean;
  /** The message it starts with. */
  firstMessage?: JsonObject;
  /** Where it comes from. None: a person started it. */
  origin?: "fork" | "sideChat" | "child";
  /** The URLs of its linked pull requests, the latest last. */
  pullRequests: string[];
}

interface Queued {
  frame: JsonObject;
  sub?: number;
  /** The last seq this frame carries, for `lagged`. */
  seq?: number;
}

/** A `getTurn` call that waits for its turn to end, or for its deadline. */
interface Waiting {
  id: number;
  session: string;
  turn: string;
  offset: number;
  deadline: number;
}

interface Watch {
  /** The session. Empty for a watch on the list. */
  session: string;
  /** What it follows: a session's events (with the waiting messages and the requests said last), its changed files (with the list and the state of git sent last), a terminal, or the list. */
  follows:
    | { kind: "events"; queue: string; asks: string }
    | { kind: "account" }
    | { kind: "projects"; told: Told }
    | { kind: "machines" }
    | { kind: "schedules"; told: JsonObject[] }
    | { kind: "agents" }
    | { kind: "engineUpdate"; told: string }
    | { kind: "notes"; told: ToldNotes }
    | { kind: "changes"; ask: Ask; sent: string }
    | { kind: "terminal"; terminal: string }
    | { kind: "terminals"; sent: Map<string, string> }
    | { kind: "pullRequests"; sent: Map<string, JsonObject> }
    | ({ kind: "sessions" } & ListWatch);
  /** The last seq the app has read on this subscription. */
  read: number;
}

/**
 * Changes where people put a session. A session whose first row has no `listing` stands for an older server's, which
 * ignores this. Undefined takes a field out.
 */
function relist(session: Session, change: { pinned?: boolean; settled?: boolean; snoozedUntil?: string | undefined }): void {
  if (!session.row.listing) return;
  const listing = { ...(session.row.listing as JsonObject), ...change };
  session.row.listing = Object.fromEntries(Object.entries(listing).filter(([, value]) => value !== undefined)) as JsonObject;
}

/** A message that waits, as `sessionLive` and `sessionQueue` say it. */
const said = (queued: QueuedMessage) => ({
  turn: queued.id,
  text: queued.text,
  held: isHeld(queued),
  ...(isHeld(queued) ? { heldBy: queued.byPerson ? "person" : "engine" } : {}),
});

/** The message that a session starts with, until it has an event. */
const first = ({ events, firstMessage }: Session): JsonObject => (firstMessage && events.length === 0 ? { firstMessage } : {});

/** One app's connection. */
export interface Connection {
  helloed: boolean;
  /** The connection is a guest's, not the owner's. */
  guest: boolean;
  /** The connection is a third-party app's. */
  thirdParty: boolean;
  /** The features the app listed in its hello. */
  offered: string[];
  openedAt: number;
  closing?: number;
  outbox: Queued[];
  paused: boolean;
  watches: Map<number, Watch>;
  nextSub: number;
  waits: Waiting[];
}

const connection = (openedAt: number): Connection => ({
  helloed: false,
  guest: false,
  thirdParty: false,
  offered: [],
  openedAt,
  outbox: [],
  paused: false,
  watches: new Map(),
  nextSub: 1,
  waits: [],
});

const noSession = (id: Json | undefined) => new Refusal("session_not_found", `No session ${String(id)}.`, "session");
const offline = () => new Refusal("computer_offline", "The computer is offline.", "session");

/** Its agent has no message yet, so its start can still end. */
const starts = ({ row, events }: Session) => events.length === 0 && (row.state === "starting" || row.state === "failed");
const isOffline = ({ row }: Session) => (row.where as JsonObject | undefined)?.online === false;

/**
 * The fake server. A scenario plays on one connection: `connect` opens it again. `open` adds more, for a server that
 * several apps use, and `as` says which one the next calls are about.
 */
export class FakeServer implements Target {
  /** Hears of each turn that starts, for a test that answers it with `emit` and `emitDelta`. */
  onTurn?: (session: string, turn: string) => void;
  private clock = 0;
  private token?: string;
  private tokenExpiresMs?: number;
  private queueLimit = QUEUE;
  private sessions = new Map<string, Session>();
  /** By who sent the key: one person's key never gets another person's answer. Each has its call, its arguments and its first answer. */
  private remembered = new Map<string, { call: string; args: string; answer: Answer }>();
  private turnCounter = 100;
  private terminalCounter = 100;
  private sessionCounter = 100;
  private attachmentCounter = 100;
  private askCounter = 0;
  private attachments = new Set<string>();
  private uploads = new FakeUploads();
  private commands = new FakeCommands();
  private codeHost = new FakeCodeHost();
  /** The person's name and email for git. */
  private gitIdentity: JsonObject = {};
  private start: SetupStart = {};
  private account: Pick<Setup, "orgs" | "projects"> = {};
  private projects = new FakeProjects([]);
  private projectFolders: NonNullable<Setup["projectFolders"]> = {};
  private machines = new FakeMachines([]);
  private settings = new FakeEngineSettings();
  private mcp = new FakeMcpServers();
  private schedules = this.schedulesOf([]);
  private agents = new FakeAgents([]);
  private custom = new FakeCustomAgents();
  private memory = new FakeSharedMemory(undefined, "");
  private uiWaits: UiWait[] = [];
  private connections = 0;
  private limits = LIMITS;
  /** The engine opened the connection itself, to Gateway. */
  private connectsOut = false;

  /** The connection that sends, receives and is checked now. */
  private app: Connection = connection(0);
  private apps = [this.app];

  setup(setup: Setup): void {
    this.token = setup.token;
    this.tokenExpiresMs = setup.tokenExpiresMs;
    this.queueLimit = setup.queue ?? QUEUE;
    this.limits = { ...LIMITS, ...setup.limits };
    this.start = setup.start ?? {};
    this.account = { orgs: setup.orgs ?? [], projects: setup.projects ?? [] };
    this.projects = new FakeProjects(setup.projects ?? []);
    this.projectFolders = setup.projectFolders ?? {};
    this.machines = new FakeMachines(setup.machines ?? []);
    this.settings = new FakeEngineSettings();
    this.mcp = new FakeMcpServers();
    this.schedules = this.schedulesOf(setup.schedules ?? []);
    this.agents = new FakeAgents(setup.agents ?? []);
    this.memory = new FakeSharedMemory(setup.notes, this.now());
    this.connectsOut = setup.connectsOut ?? false;
    for (const session of setup.sessions ?? []) this.add(session);
  }

  private schedulesOf(schedules: SetupSchedule[]): FakeSchedules {
    return new FakeSchedules([...schedules], () => this.now(), (id) => this.projects.nameOf(id));
  }

  /** One more session. Each watch on the list hears of it. */
  add({ row, events = [], workspace, terminals = [], tools = [], notIncluded = false, firstMessage }: SetupSession): void {
    const session: Session = {
      ...this.emptySession({ ...row }),
      workspace: new FakeWorkspace(workspace ?? {}, this.now()),
      tools,
      notIncluded,
      ...(firstMessage && { firstMessage }),
      terminals: terminals.map(({ id, kind, command, state = "running", output = "", agentInputs = [] }) => {
        const terminal = new FakeTerminal(id, kind, state, 80, 24, this.now()).runs(command);
        terminal.agentInputs = agentInputs;
        terminal.print(new TextEncoder().encode(output), this.limits.terminalKeptBytes);
        return terminal;
      }),
    };
    this.sessions.set(String(row.id), session);
    for (const event of events) this.store(session, event);
    this.sendChanges();
  }

  private emptySession(row: JsonObject): Session {
    return {
      row,
      events: [],
      partials: new Map(),
      prompts: new Map(),
      turns: new Map(),
      queue: [],
      asks: new FakeAsks(),
      lastText: new Map(),
      workspace: new FakeWorkspace({}, this.now()),
      terminals: [],
      tools: [],
      notIncluded: false,
      pullRequests: [],
      joined: new Map(),
    };
  }

  connect(): void {
    this.connections += 1;
    const old = this.app;
    this.app = { ...connection(this.clock), nextSub: old.nextSub };
    this.apps = [...this.apps.filter((app) => app !== old), this.app];
  }

  /** One more connection, next to the others. */
  open(): Connection {
    this.connections += 1;
    const app = connection(this.clock);
    this.apps.push(app);
    return app;
  }

  close(app: Connection): void {
    this.apps = this.apps.filter((other) => other !== app);
  }

  /** Runs `work` with `app` as the connection it is about. */
  as<T>(app: Connection, work: () => T): T {
    const before = this.app;
    this.app = app;
    try {
      return work();
    } finally {
      this.app = before;
    }
  }

  /** Runs `work` for each connection. */
  private each(work: () => void): void {
    for (const app of [...this.apps]) this.as(app, work);
  }

  /** The turn that runs in a session. */
  running(session: string): string | undefined {
    return this.sessions.get(session)?.running;
  }

  send(frame: JsonObject): void {
    if (this.app.closing !== undefined) return;
    if (!this.app.helloed) {
      this.hello(frame);
      return;
    }
    if (typeof frame.call !== "string" || typeof frame.id !== "number") {
      this.closeWith(1008, { error: new Refusal("invalid_request", "A message after hello is a call.").object() });
      return;
    }
    const id = frame.id;
    const args = (frame.args ?? {}) as JsonObject;
    if (frame.call === "getTurn" && this.waitForTurn(id, args)) return;
    // What the call makes happen after its answer, such as the first pushes of a watch.
    const after: (() => void)[] = [];
    const answer = this.call(frame.call, args, after);
    this.push({ frame: { id, ...answer } });
    for (const effect of after) effect();
    this.sendChanges();
  }

  receive(): Received {
    if (this.app.paused) return { quiet: true };
    const next = this.app.outbox.shift();
    if (next) {
      if (next.sub !== undefined && next.seq !== undefined) {
        const watch = this.app.watches.get(next.sub);
        if (watch) watch.read = next.seq;
      }
      return { frame: next.frame };
    }
    if (this.app.closing !== undefined) return { closed: this.app.closing };
    return { quiet: true };
  }

  advance(ms: number): void {
    this.clock += ms;
    this.endUiWaits();
    this.continueAtResets();
    this.answerWaits((wait) => wait.deadline <= this.clock);
    this.sendChanges();
    this.each(() => {
      const { app } = this;
      if (app.closing !== undefined) return;
      if (!app.helloed && this.clock - app.openedAt >= HELLO_WITHIN_MS) app.closing = 1008;
      else if (app.helloed && this.tokenExpiresMs !== undefined && this.clock >= this.tokenExpiresMs) app.closing = 4001;
    });
  }

  emit(emit: JsonObject): void {
    if (emit.computer !== undefined) this.computer(emit.computer as JsonObject);
    else if (emit.note !== undefined) this.memory.agentWrites(emit.note as JsonObject, this.now());
    else if (emit.event === undefined) this.act(emit);
    else this.happen(emit);
    this.sendChanges();
  }

  /** The engine stores an event, and does what follows from it. */
  private happen(emit: JsonObject): void {
    const session = this.session(emit.session);
    const stored = this.store(session, emit.event as JsonObject, emit.turn as string | undefined);
    session.row.updatedAt = this.now();
    const sessionId = String(emit.session);
    this.fanOut(sessionId, "sessionEvents", { session: sessionId, events: [stored] }, Number(stored.seq));
    const event = emit.event as JsonObject;
    if (event.kind === "turnEnd") {
      const ended = (turn: string) => (session.joined.get(turn) ?? turn) === String(event.turnId);
      this.answerWaits((wait) => wait.session === sessionId && ended(wait.turn));
      // A turn that was stopped or failed holds what waits: the person reads it first.
      if (!session.now && event.status !== "completed") {
        session.queue = session.queue.map((queued) => ({ ...queued, byEnd: true }));
      }
      session.now = false;
      this.runQueue(sessionId);
    }
    if (event.kind === "turnStart") this.onTurn?.(sessionId, String(event.turnId));
  }

  emitDelta(emit: JsonObject): void {
    const session = this.session(emit.session);
    const delta = emit.delta as JsonObject;
    const id = String(delta.id);
    const text = String(delta.text);
    const kind = typeof delta.kind === "string" ? { kind: delta.kind } : {};
    if (typeof delta.offset === "number") {
      const old = session.partials.get(id);
      session.partials.set(id, { ...old, ...kind, text: (old?.text ?? "").slice(0, delta.offset) + text });
    } else if (text === "") session.partials.delete(id);
    else session.partials.set(id, { ...kind, text });
    this.fanOut(String(emit.session), "sessionDelta", { session: String(emit.session), delta });
  }

  pause(): void {
    this.app.paused = true;
  }

  resume(): void {
    this.app.paused = false;
  }

  // The connection.

  private now(): string {
    return new Date(START_MS + this.clock).toISOString();
  }

  private serverHello(): JsonObject {
    const hello: JsonObject = {
      protocol: 2,
      server: {
        kind: "engine",
        version: "fake",
        connection: `co_${this.connections}`,
        ...(this.connectsOut ? { machine: "fake-computer" } : {}),
      },
      features: ["sessions", "workspace", "terminals", "chatSettings", "fullWorkspace", "sharedCommands", "commandHistory", "sessionLifecycle", "relatedSessions", "sessionCards", "workspaceExtras", "sessionRequests", "agentWork", "sessionDetails", "projectSettings", "projectFiles", "cloudProjects", "cloudClones", "folders", "nestedSessions", "machines", "projects", "noProject", "engineSettings", "mcpServers", "schedules", "mergeBack", "agents", "agentAccounts", "customAgents", "agentInstalls", "planAccount", "pullRequests", "deleteFile", "rewindFiles", "messageDelivery", "sharedMemory", "startNotes", "ownWorktrees", "pullRequestWatch", "gitSetup", "terminalList", "commitFiles", "cancelStart", "keepSignIn", "freshStore", "queueHeldBy", "signOutStopsAgents", "engineUpdate", "sessionsByPerson", "schedulesByPerson"],
      limits: this.limits,
      now: this.now(),
    };
    if (this.tokenExpiresMs !== undefined) {
      hello.auth = { person: "pe_fake", expiresAt: new Date(START_MS + this.tokenExpiresMs).toISOString() };
    }
    return hello;
  }

  private hello(frame: JsonObject): void {
    const hello = frame.hello as JsonObject | undefined;
    if (!hello || typeof hello !== "object") {
      this.closeWith(1008, { error: new Refusal("invalid_request", "The first message is a hello.").object() });
    } else if (hello.protocol !== 2) {
      const refusal = new Refusal("protocol_unsupported", "This server speaks protocol 2.", "protocol", {
        hello: this.serverHello(),
      });
      this.closeWith(1008, { error: refusal.object() });
    } else if (this.token !== undefined && !this.connectsOut && hello.token !== this.token) {
      this.closeWith(1008, { error: new Refusal("invalid_token", "The token is not valid.").object() });
    } else {
      this.app.helloed = true;
      this.app.guest = hello.token === GUEST_TOKEN;
      this.app.thirdParty = hello.token === APP_TOKEN;
      this.app.offered = Array.isArray(hello.features) ? hello.features.map(String) : [];
      this.push({ frame: { hello: this.serverHello() } });
      for (const { request } of this.uiWaits) this.sendRequest(request);
    }
  }

  private closeWith(code: number, frame: JsonObject): void {
    this.push({ frame });
    this.app.closing = code;
  }

  private push(item: Queued): void {
    this.app.outbox.push(item);
  }

  /** Sends a push to each watch of a session's events. */
  private fanOut(sessionId: string, event: string, payload: JsonObject, seq?: number): void {
    this.each(() => {
      for (const [sub, watch] of [...this.app.watches]) {
        if (watch.session === sessionId && watch.follows.kind === "events") this.sendTo(sub, event, payload, seq);
      }
    });
  }

  /** Sends a push to one subscription. A full queue ends it with `lagged`. False: it ended. */
  private sendTo(sub: number, event: string, payload: JsonObject, seq?: number): boolean {
    if (this.app.outbox.length < this.queueLimit) {
      this.push({ frame: { event, sub, payload }, sub, seq });
      return true;
    }
    this.app.outbox = this.app.outbox.filter((item) => item.sub !== sub);
    const watch = this.app.watches.get(sub);
    if (watch) {
      this.app.watches.delete(sub);
      const lagged: JsonObject = watch.session === "" ? {} : { session: watch.session };
      if (watch.follows.kind === "events") lagged.after = watch.read;
      if (watch.follows.kind === "terminal") lagged.terminal = watch.follows.terminal;
      this.push({ frame: { event: "lagged", sub, payload: lagged } });
    }
    return false;
  }

  // The operations.

  private call(name: string, args: JsonObject, after: (() => void)[]): Answer {
    const required = REQUIRED[name];
    const changes = CHANGES_STATE.has(name);
    const checked = Refusal.answer(() => {
      if (!required) throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
      // Before any other check: a guest learns nothing from which check fails, and never gets the owner's answer.
      if (this.app.guest && INTERNAL.has(name)) throw new Refusal("owner_only", "Only the session's owner may do this.");
      if (this.app.thirdParty && INTERNAL.has(name)) throw new Refusal("client_scope", `${name} is for Nexus apps only.`);
      if (changes && typeof args.idempotencyKey !== "string") {
        throw new Refusal("idempotency_key_required", `${name} changes state: send idempotencyKey.`, "idempotencyKey");
      }
      for (const field of required) {
        if (args[field] === undefined) throw new Refusal("invalid_request", `${name} needs ${field}.`, field);
      }
      return {};
    });
    if ("error" in checked) return checked;
    const key = `${this.app.guest ? "guest" : "owner"} ${String(args.idempotencyKey)}`;
    const seen = changes ? this.remembered.get(key) : undefined;
    // A call that took the session away, sent again, still gets its first answer.
    const gone = seen !== undefined && !this.sessions.has(String(args.session));
    const shown = Refusal.answer(() => {
      if (args.session !== undefined && !gone && !this.shows(this.session(args.session))) throw noSession(args.session);
      return {};
    });
    if ("error" in shown) return shown;
    const reached = Refusal.answer(() => {
      if (args.session !== undefined && !gone && isOffline(this.session(args.session)) && !WITHOUT_COMPUTER.has(name)) throw offline();
      return {};
    });
    if (!changes) return "error" in reached ? reached : Refusal.answer(() => this.read(name, args, after));
    const { idempotencyKey: _, notes, ...rest } = args;
    // The notes can change between two tries of one start.
    const fingerprint = JSON.stringify(name === "createSession" ? rest : { ...rest, notes });
    if (seen) {
      if (seen.call === name && seen.args === fingerprint) return seen.answer;
      return { error: new Refusal("idempotency_key_reused", "This key went with other arguments.", "idempotencyKey").object() };
    }
    // Not a first answer: the person can do it again once the computer is back.
    if ("error" in reached) return reached;
    const answer = Refusal.answer(() => this.change(name, args, after));
    // An answer that names a wrong argument is not a first answer: the app fixes the call and sends it again.
    if (!("error" in answer && AGAIN.has(String(answer.error.code)))) {
      this.remembered.set(key, { call: name, args: fingerprint, answer });
    }
    return answer;
  }

  private read(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    switch (name) {
      case "ping":
        return { now: this.now() };
      case "unwatch":
        this.app.watches.delete(Number(args.sub));
        return {};
      case "listSessions":
        if (args.within !== undefined) this.session(args.within);
        return { rows: this.rows(args), next: null };
      case "watchAccount": {
        const sub = this.newSub();
        after.push(() => {
          this.app.watches.set(sub, { session: "", follows: { kind: "account" }, read: 0 });
          const all = { reset: true, more: false, ...this.account, removedOrgs: [], removedProjects: [] };
          this.sendTo(sub, "accountChanged", all);
        });
        return { sub };
      }
      case "watchProjects": {
        const sub = this.newSub();
        after.push(() => {
          const told = this.projects.now(this.nexusApp());
          this.app.watches.set(sub, { session: "", follows: { kind: "projects", told }, read: 0 });
          const all = projectsChange({ projects: new Map(), clones: new Map() }, told, true);
          if (all) this.sendTo(sub, "projectsChanged", all);
        });
        return { sub };
      }
      case "watchTerminals": {
        const session = this.session(args.session);
        const sub = this.newSub();
        after.push(() => {
          const terminals = this.terminalPage(session, {}).terminals as JsonObject[];
          const follows = { kind: "terminals" as const, sent: withoutHead(terminals) };
          this.app.watches.set(sub, { session: String(args.session), follows, read: 0 });
          this.sendTo(sub, "terminalsChanged", { session: args.session!, reset: true, more: false, terminals, removed: [] });
        });
        return { sub };
      }
      case "watchPullRequests": {
        const sub = this.newSub();
        after.push(() => {
          const sent = this.codeHost.watched(this.sessions);
          this.app.watches.set(sub, { session: "", follows: { kind: "pullRequests", sent }, read: 0 });
          const all = { reset: true, more: false, sessions: [...sent.values()], removed: [] };
          this.sendTo(sub, "pullRequestsChanged", all);
        });
        return { sub };
      }
      case "watchMachines": {
        const sub = this.newSub();
        after.push(() => {
          this.app.watches.set(sub, { session: "", follows: { kind: "machines" }, read: 0 });
          this.sendTo(sub, "machinesChanged", this.machines.list());
        });
        return { sub };
      }
      case "watchSchedules": {
        const sub = this.newSub();
        after.push(() => {
          const told = this.schedules.list();
          this.app.watches.set(sub, { session: "", follows: { kind: "schedules", told }, read: 0 });
          this.sendTo(sub, "schedulesChanged", { reset: true, schedules: told, removed: [] });
        });
        return { sub };
      }
      case "listSchedules":
        return { schedules: this.schedules.list() };
      case "getSchedule":
        return this.schedules.get(args);
      case "setScheduleWebhook":
        return this.schedules.webhook(args);
      case "watchAgents": {
        ownComputer(args);
        const sub = this.newSub();
        after.push(() => {
          this.app.watches.set(sub, { session: "", follows: { kind: "agents" }, read: 0 });
          this.sendTo(sub, "agentsChanged", this.agents.list());
        });
        return { sub };
      }
      case "watchEngineUpdate": {
        const sub = this.newSub();
        after.push(() => {
          const all = updateWaitsFor(this.sessions, this.agents.list().agents as JsonObject[]);
          this.app.watches.set(sub, { session: "", follows: { kind: "engineUpdate", told: JSON.stringify(all) }, read: 0 });
          this.sendTo(sub, "engineUpdateChanged", all);
        });
        return { sub };
      }
      case "watchSharedMemory": {
        const sub = this.newSub();
        after.push(() => {
          const told = this.memory.told();
          this.app.watches.set(sub, { session: "", follows: { kind: "notes", told }, read: 0 });
          const all = notesChange(undefined, told);
          if (all) this.sendTo(sub, "sharedMemoryChanged", all);
        });
        return { sub };
      }
      case "listNotes":
      case "getNote":
      case "listNoteRepositories":
      case "readNotesForCloud":
        return this.memory.read(name, args);
      case "checkAgents": {
        ownComputer(args);
        const answer = this.agents.check(args);
        after.push(() => this.tellAgents());
        return answer;
      }
      case "watchSessions": {
        if (args.within !== undefined) this.session(args.within);
        const sub = this.newSub();
        after.push(() => {
          const rows = this.rows(args);
          const sent = new Map(rows.map((row) => [String(row.id), JSON.stringify(row)]));
          this.app.watches.set(sub, { session: "", follows: { kind: "sessions", filter: args, sent }, read: 0 });
          for (const payload of listPages(rows)) if (!this.sendTo(sub, "sessionsChanged", payload)) return;
        });
        return { sub };
      }
      case "getSession": {
        const session = this.session(args.session);
        return { row: this.row(session), prompts: [...session.prompts.values()] as unknown as Json[], turn: this.current(session), ...session.asks.now, ...first(session) };
      }
      case "listSessionEvents": {
        const session = this.session(args.session);
        const from = this.after(session, args.after);
        const limit = typeof args.limit === "number" ? args.limit : 100;
        return { events: session.events.filter((event) => Number(event.seq) > from).slice(0, limit), head: session.events.length };
      }
      case "watchSession":
        return this.watch(args, after);
      case "getTurn":
        return this.turnPage(args.session, args.turn, args.offset);
      case "listProjects":
        return { projects: this.projects.list(args) };
      case "signInEngine":
        for (const field of ["gateway", "org"]) {
          if (args[field] === "") throw new Refusal("invalid_request", `${field} is empty.`, field);
        }
        return {};
      case "signOutEngine":
      case "startFreshStore":
        return {};
      case "listSessionTools": {
        const tools = this.session(args.session).tools.map(({ name: tool, server, requires = [] }): JsonObject => ({
          name: tool,
          ...(server === undefined ? {} : { server }),
          requires,
          available: requires.every((feature) => this.offers(feature)),
        }));
        const { items, next } = page(tools, args, this.limits.tools);
        return { tools: items, ...next };
      }
      case "resolveSessionStart":
        return this.startOf(args);
      case "answerUiRequest":
        return this.answerRequest(args, after);
      case "getSessionPullRequests":
        return pullsOf(this.session(args.session));
      case "getGitIdentity":
        this.session(args.session);
        return this.gitIdentity;
      case "draftSessionText":
        this.session(args.session);
        return draftText(args.kind);
      case "getPullRequest":
        return this.codeHost.page(this.session(args.session), args.url);
      case "listCustomAgents":
      case "reviewCustomAgent":
        return this.customAgents(name, args, after);
      case "listFolders":
        return this.projects.folders(args);
      case "getProjectSettings":
        return this.projects.settings(args.project);
      case "searchProjectFiles":
        // The project's own refusal first.
        this.projects.settings(args.project);
        return searchProjectFiles(this.projectFolders[String(args.project)] ?? {}, args, this.limits.searchMatches);
      case "getEngineSettings":
        return this.settings.now();
      case "listMcpServers":
        return this.mcp.now();
      case "getProjectCommands":
        return this.commands.of(this.namedProject(args));
      case "readTaskOutput":
      case "getSessionConnection":
        return readAgentWork(name, this.session(args.session));
      default:
        return this.readWorkspace(name, args, after);
    }
  }

  private change(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    if (name === "createSession") return this.createSession(args, after);
    if (name === "uploadAttachment") return this.upload(args);
    if (name === "cloneProject" || name === "cloneCloudProject") {
      const answer = name === "cloneProject" ? this.projects.clone(args) : this.projects.cloneCloud(args);
      after.push(() => {
        this.sendProjects();
        this.projects.cloneEnds(String((answer.clone as JsonObject).id));
      });
      return answer;
    }
    if (name === "addProject") return this.projects.add(args);
    if (name === "changeMachine") return this.changeMachine(args, after);
    if (name === "signInAgent" || name === "continueAgentSignIn" || name === "changeAgent") {
      ownComputer(args);
      const does = { signInAgent: "signIn", continueAgentSignIn: "continue", changeAgent: "change" } as const;
      const answer = this.agents[does[name]](args);
      after.push(() => this.tellAgents());
      return answer;
    }
    if (name.endsWith("CustomAgent")) return this.customAgents(name, args, after);
    if (MEMORY_CHANGES.has(name)) return this.memory.change(name, args, this.now());
    if (name === "installAgent" || name === "cancelAgentInstall") {
      const { installs } = this.agents;
      const answer = name === "installAgent" ? installs.install(args) : installs.cancel(args);
      after.push(() => this.tellAgents());
      return answer;
    }
    if (name === "updateProject") return this.projects.update(args);
    if (name === "updateEngineSettings") return this.settings.update(args);
    if (name === "changeMcpServer") return this.mcp.change(args);
    if (name === "removeProject") {
      const removed = this.projects.remove(args);
      this.schedules.without(args.project);
      return removed;
    }
    if (name === "ownSessionWorktrees") return ownWorktrees(args, (session) => this.sessions.has(session));
    if (name === "addSchedule") return this.schedules.add(args);
    if (name === "updateSchedule") return this.schedules.update(args);
    if (name === "deleteSchedule") return this.schedules.remove(args);
    if (name === "runSchedule") return this.runSchedule(args, after);
    if (name === "setGitIdentity") {
      this.gitIdentity = gitIdentity(args);
      return {};
    }
    if (name === "setProjectCommands") return this.commands.set(this.namedProject(args), args.commands);
    const session = this.session(args.session);
    const sessionId = String(args.session);
    switch (name) {
      case "changeSessionPullRequests":
        if (changePulls(session, args.change as JsonObject) && !session.running && session.prompts.size === 0) {
          relist(session, { settled: true });
          if ((args.change as JsonObject).archive === true) session.row.archived = true;
        }
        return pullsOf(session);
      case "changePullRequest":
        return this.codeHost.change(session, args);
      case "mergePullRequest":
        return this.codeHost.merge(session, args);
      case "changePullRequestWatch":
        return this.codeHost.changeWatch(String(args.session), session, args.change as JsonObject);
      case "writeSessionUpload": {
        const bytes = this.uploads.of(args);
        const sha256 = session.workspace.write(String(args.path), bytes, args.baseSha256, Infinity);
        this.uploads.used(args);
        after.push(() => this.changed(sessionId));
        return { sha256, size: bytes.length };
      }
      case "sendSessionMessage": {
        const setting = ["team", "webSearch"].find((name) => args[name] !== undefined);
        if (setting && session.row.kind !== "chat") {
          throw new Refusal("invalid_request", `Only a chat takes ${setting}.`, setting);
        }
        if (args.turn !== undefined && !this.connectsOut) {
          throw new Refusal("invalid_request", "Only Gateway names a message's turn.", "turn");
        }
        if (!["steer", "wait"].includes(String(args.delivery ?? "wait"))) {
          throw new Refusal("invalid_request", "A message steers the running turn, or waits.", "delivery");
        }
        const id = args.turn === undefined ? `tu_${this.turnCounter++}` : String(args.turn);
        session.row.actedAt = this.now();
        delete session.row.limited;
        relist(session, { settled: false });
        session.queue = goOn(session.queue);
        const { running } = session;
        if (args.delivery === "steer" && running && !isOffline(session) && STEERS.has(String(session.row.agent))) {
          session.joined.set(id, running);
          after.push(() => this.happen({ session: sessionId, turn: running, event: { kind: "user", text: String(args.text) } }));
          return { turn: id, queued: false };
        }
        if (session.running || isOffline(session)) {
          session.turns.set(id, { id, state: "queued" });
          session.queue.push({ id, text: String(args.text) });
          return { turn: id, queued: true, position: session.queue.length };
        }
        session.turns.set(id, { id, state: "queued" });
        after.push(() => {
          this.happen({ session: sessionId, event: { kind: "user", text: String(args.text) } });
          this.happen({ session: sessionId, turn: id, event: { kind: "turnStart", turnId: id } });
        });
        return { turn: id, queued: false };
      }
      case "changeQueuedMessage": {
        const added = (args.change as JsonObject).attachments;
        const unknown = Array.isArray(added) ? added.find((id) => !this.attachments.has(String(id))) : undefined;
        if (unknown !== undefined) {
          throw new Refusal("invalid_request", `The session has no upload ${String(unknown)}.`, "attachments");
        }
        const { queue, turn } = changeQueue(session.queue, String(args.message), args.change as JsonObject);
        session.queue = queue;
        if (turn) session.turns.set(String(args.message), { id: String(args.message), state: turn });
        const now = (args.change as JsonObject).kind === "sendNow" && session.running !== undefined;
        if (now) session.now = true;
        after.push(() => (now ? this.interrupt(sessionId) : this.runQueue(sessionId)));
        return {};
      }
      case "interruptSession":
        after.push(() => this.interrupt(sessionId));
        return {};
      case "addSessionCard": {
        const card = args.card as JsonObject;
        if (card.kind !== "voiceCall" && card.kind !== "receipt") {
          throw new Refusal("invalid_request", "Only a voice call or a receipt can be added.", "card");
        }
        after.push(() => this.happen({ session: sessionId, event: card }));
        return {};
      }
      // An approved delete deletes. A new session does not start: a scenario makes one itself.
      case "answerSessionRequest": {
        const deletes = session.asks.answer(args);
        if (deletes !== undefined) after.push(() => this.remove(deletes));
        return {};
      }
      case "undoSessionAction":
        this.archive(session.asks.undo(args.run, this.clock), false);
        return {};
      case "answerSessionPrompt": {
        const requestId = String(args.requestId);
        const prompt = session.prompts.get(requestId);
        if (!prompt) throw new Refusal("prompt_not_open", `Prompt ${requestId} is not open.`, "requestId");
        if (args.answers !== undefined && args.decision !== "allow") {
          throw new Refusal("invalid_request", "Only an allowed prompt has answers.", "answers");
        }
        if (args.answers) {
          const asked = session.events.map((stored) => stored.event as JsonObject).findLast((event) => event.kind === "approval" && event.requestId === requestId);
          const unfit = unfitAnswers(asked?.input as JsonObject | undefined, args.answers as Record<string, string[]>);
          if (unfit) throw new Refusal("invalid_request", unfit, "answers");
        }
        if (prompt.feature !== undefined) {
          this.mustOffer(prompt.feature);
          if (args.decision !== "deny") {
            throw new Refusal("invalid_request", "Answer this prompt with answerUiRequest, or deny.", "decision");
          }
          this.uiWaits = this.uiWaits.filter((wait) => wait.request.id !== requestId);
        }
        session.prompts.delete(requestId);
        const event = { kind: "approvalResolved", requestId, decision: String(args.decision), message: args.message ?? null };
        after.push(() => this.happen({ session: sessionId, event }));
        return {};
      }
      case "configureSession": {
        if (args.via !== undefined && args.agent === undefined) {
          throw new Refusal("invalid_request", "Who pays changes only with the agent.", "via");
        }
        const changes = args.agent !== undefined && args.agent !== session.row.agent;
        if (changes && args.expectedAgent !== undefined && args.expectedAgent !== session.row.agent) {
          throw new Refusal("invalid_request", "The session has another agent now.", "expectedAgent");
        }
        if (typeof args.fast === "boolean") {
          if (session.row.fast !== undefined) session.row.fast = args.fast;
          else if (args.fast) throw new Refusal("invalid_request", "This session cannot have fast mode.", "fast");
        }
        for (const field of ["agent", "model", "effort", "mode"]) {
          if (typeof args[field] === "string") session.row[field] = args[field];
        }
        if (session.row.model === "") session.row.model = null;
        if (session.row.effort === "") delete session.row.effort;
        return { row: this.row(session) };
      }
      case "updateSession": {
        const until = args.snoozedUntil;
        const limited = session.row.limited as JsonObject | undefined;
        if (typeof args.name === "string" && args.name !== "") this.checkName(args.name, sessionId);
        if (args.continueAtReset === true && limited?.resetsAt === undefined) {
          const message = "This session is not waiting for a plan's usage limit to reset.";
          throw new Refusal("invalid_request", message, "continueAtReset");
        }
        if (typeof until === "string" && !TIME.test(until)) {
          throw new Refusal("invalid_request", "snoozedUntil is a time, as RFC 3339 writes it.", "snoozedUntil");
        }
        if (typeof args.title === "string" && args.title.trim() !== "") session.row.title = args.title.trim();
        if (typeof args.archived === "boolean") session.row.archived = args.archived;
        // Any other change here leaves the time alone.
        if (args.title !== undefined || args.archived !== undefined) session.row.updatedAt = this.now();
        // A row with no name in it stands for an older server's, which ignores this.
        if (typeof args.name === "string" && session.row.name !== undefined) session.row.name = args.name;
        if (typeof args.continueAtReset === "boolean" && limited) {
          session.row.limited = { ...limited, scheduled: args.continueAtReset };
        }
        // It rests now, so it does not go on by itself when the limit resets.
        if (args.archived === true || args.settled === true) delete session.row.limited;
        if (typeof args.pinned === "boolean") relist(session, { pinned: args.pinned });
        if (typeof args.settled === "boolean") relist(session, { settled: args.settled });
        if (typeof until === "string") {
          relist(session, { snoozedUntil: Date.parse(until) > START_MS + this.clock ? until : undefined });
        }
        return { row: this.row(session) };
      }
      case "deleteSession":
        after.push(() => this.remove(sessionId));
        return {};
      case "cancelSessionStart":
        if (!starts(session)) throw new Refusal("session_started", "This session has started.");
        after.push(() => this.remove(sessionId));
        return {};
      case "changeTask":
      case "compactSession":
      case "stopSessionSetup":
      case "restoreSessionFiles":
      case "rewindSessionWithFiles":
      case "changeSessionWorktree":
        return changeAgentWork(name, session, args, (event) => after.push(() => this.store(session, event)));
      case "startFromSession":
        return this.startFrom(sessionId, session, args.start as JsonObject, after);
      case "finishSession":
        return this.finish(sessionId, session, String(args.how), after);
      default:
        return this.changeWorkspace(name, session, args, after);
    }
  }

  /** The project that a call names, or the one of the session it names. */
  private namedProject({ project, session }: JsonObject): string {
    if ((project === undefined) === (session === undefined)) {
      throw new Refusal("invalid_request", "Name a project or a session.", "project");
    }
    if (project !== undefined) return this.projects.named(project);
    const own = this.session(session).row.project;
    if (typeof own !== "string") throw new Refusal("invalid_request", "The session has no project.", "session");
    return own;
  }

  // Sessions on a person's computer.

  /** Gateway sees only what remote control includes. Gateway shows a computer's sessions to nobody but their owner.
   * One on an agent of the person's own needs an app that shows reviews. */
  private shows(session: Session): boolean {
    const onComputer = (session.row.where as JsonObject | undefined)?.online !== undefined;
    const hidden = session.row.customAgent !== undefined && !this.offers("customAgents");
    return !(this.connectsOut && session.notIncluded) && !(this.app.guest && onComputer) && !hidden;
  }

  /** `{machine, online}`: a computer connects or goes away. `{machine, off: true}`: its remote control goes off. */
  private computer({ machine, online, off }: JsonObject): void {
    for (const [id, session] of [...this.sessions]) {
      const where = session.row.where as JsonObject;
      if (where.machine !== machine) continue;
      if (off === true) {
        this.sessions.delete(id);
        this.endWatches(id, () => true, new Refusal("access_revoked", "Remote control is off on that computer."));
        continue;
      }
      session.row.where = { ...where, online: online === true };
      if (online !== true) this.endWatches(id, (watch) => watch.follows.kind !== "events", offline());
      // The first message that waited starts. The others wait for its turn, as on any engine.
      else this.runQueue(id);
    }
  }

  private endWatches(sessionId: string, which: (watch: Watch) => boolean, refusal: Refusal): void {
    this.each(() => {
      for (const [sub, watch] of [...this.app.watches]) {
        if (watch.session !== sessionId || !which(watch)) continue;
        this.app.watches.delete(sub);
        this.push({ frame: { event: "subscriptionEnded", sub, payload: { error: refusal.object() } } });
      }
    });
  }

  // Starting a session.

  private startOf(intent: JsonObject): ReturnType<typeof startOf> {
    return startOf(this.start, intent, this.app.thirdParty, (agent) => this.agents.accounts(agent));
  }

  private createSession(args: JsonObject, after: (() => void)[]): JsonObject {
    const attachments = Array.isArray(args.attachments) ? args.attachments.map(String) : [];
    const text = String(args.text);
    if (text === "" && attachments.length === 0) {
      throw new Refusal("invalid_request", "A session starts with a message or an attachment.", "text");
    }
    const problem = args.notes && cloudNotesProblem(args.notes as JsonObject);
    if (problem) throw new Refusal("invalid_request", problem, "notes");
    const { start } = this.startOf(args);
    if (!attachments.every((id) => this.attachments.has(id))) throw refused("attachments");
    const value = (field: string): Json => start[field]?.value ?? null;
    const project = args.project === undefined ? null : String(args.project);
    const shown = { title: text, where: value("where"), project, agent: value("agent"), model: value("model") };
    const { row, turn } = this.newSession(shown, text, after);
    return { row, start, turn };
  }

  /** A session that starts with `text`. */
  private newSession(shown: JsonObject, text: string, after: (() => void)[]): { row: JsonObject; turn: string } {
    const id = `cs_${this.sessionCounter++}`;
    const session = this.emptySession({
      id,
      kind: "code",
      state: "running",
      org: null,
      parent: null,
      archived: false,
      createdAt: this.now(),
      updatedAt: this.now(),
      ...shown,
    });
    const turn = this.begins(id, session, text, after);
    return { row: this.row(session), turn };
  }

  /** The new session's first message starts its first turn. */
  private begins(id: string, session: Session, text: string, after: (() => void)[]): string {
    const turn = `tu_${this.turnCounter++}`;
    session.turns.set(turn, { id: turn, state: "queued" });
    this.sessions.set(id, session);
    after.push(() => {
      this.happen({ session: id, event: { kind: "user", text } });
      this.happen({ session: id, turn, event: { kind: "turnStart", turnId: turn } });
    });
    return turn;
  }

  private runSchedule(args: JsonObject, after: (() => void)[]): JsonObject {
    const kept = this.schedules.run(args);
    const { title = null, project = null, agent = null, model = null } = kept.schedule;
    const { row } = this.newSession({ title, where: { kind: "local" }, project, agent, model }, kept.prompt, after);
    this.schedules.ran(kept, String((row as JsonObject).id));
    return { row };
  }

  private startFrom(source: string, session: Session, start: JsonObject, after: (() => void)[]): JsonObject {
    if (session.origin === "sideChat") throw new Refusal("invalid_request", "Nothing starts from a side chat.");
    const kind = String(start.kind) as "fork" | "sideChat" | "child";
    if (kind === "fork" && start.account !== undefined && start.agent === undefined) {
      throw new Refusal("invalid_request", "Name the account's agent too.", "account");
    }
    const text = String(start.text ?? "");
    if (kind === "child" && text.trim() === "") throw new Refusal("invalid_request", "A subsession needs a task.", "text");
    const id = `cs_${this.sessionCounter++}`;
    const titles = { fork: session.row.title ?? "", sideChat: "Side chat", child: text };
    const { lastTurn: _, forkOf: __, ...copied } = session.row;
    const started = this.emptySession({
      ...copied,
      ...(kind === "fork" ? { forkOf: source } : {}),
      ...(start.agent === undefined ? {} : { agent: start.agent }),
      id,
      title: titles[kind],
      parent: kind === "child" ? source : null,
      state: "stopped",
      archived: false,
      createdAt: this.now(),
      updatedAt: this.now(),
    });
    started.origin = kind;
    const row = this.row(started);
    this.sessions.set(id, started);
    if (kind === "child") after.push(() => this.happen({ session: id, event: { kind: "user", text } }));
    return { row };
  }

  private finish(id: string, session: Session, how: string, after: (() => void)[]): JsonObject {
    const refuse = (message: string, param?: string) => new Refusal("invalid_request", message, param);
    switch (how) {
      case "close":
        if (session.origin !== "sideChat") throw refuse("That session is not a side chat.");
        if (session.events.length > 0) return {};
        after.push(() => {
          this.sessions.delete(id);
          this.endWatches(id, () => true, new Refusal("session_deleted", `Session ${id} was deleted.`));
        });
        return { deleted: true };
      case "sendBack":
        if (session.origin === undefined || session.origin === "child") throw refuse("This session is not a fork.");
        throw refuse("This session has no answer to bring back yet.");
      case "merge":
      case "keep":
      case "discard":
        if (how === "merge" && session.origin !== "child" && session.origin !== "sideChat") {
          const merge = session.workspace.mergeBack();
          const text = `Merged ${String(merge.branch)} into ${String(merge.into)} on this computer.`;
          if (merge.kind === "merged") after.push(() => this.store(session, { kind: "notice", text }));
          return { merge };
        }
        if (session.origin !== "child") throw refuse("This session is not a subsession.");
        // The fake's subsessions make no commits.
        if (how !== "discard") return { merge: { kind: "upToDate", branch: `nexus/${id}`, into: "main" } };
        session.row.archived = true;
        return { discarded: [id] };
      default:
        throw refuse(`This server does not know ${how}.`, "how");
    }
  }

  /** The last chunk gives the attachment its id. */
  private upload(args: JsonObject): JsonObject {
    if (args.session !== undefined) this.session(args.session);
    this.uploads.keep(args);
    if (args.done !== true) return { attachment: null };
    const id = `at_${this.attachmentCounter++}`;
    this.attachments.add(id);
    this.uploads.end(args, id);
    return { attachment: id };
  }

  /** Only an app that shows the person the review may ask for any of it. */
  private customAgents(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    if (!this.offers("customAgents")) throw new Refusal("unknown_call", `${name} is only for an app that shows reviews.`);
    const asks = [...this.sessions.values()].map((session) => session.asks);
    return this.custom.answer(name, args, asks, (id, customAgent) => {
      const text = String(args.text);
      const row = {
        id, kind: "code", title: text, state: "running", where: { kind: "local" }, org: null, project: String(args.project),
        agent: "acp", customAgent, model: null, parent: null, archived: false, createdAt: this.now(), updatedAt: this.now(),
      };
      const session = this.emptySession(row);
      this.begins(id, session, text, after);
    });
  }

  // The requests that wait for one of the owner's apps.

  /** Whether this connection is the owner's Nexus app and offers the feature. */
  private offers(feature: string): boolean {
    return this.app.helloed && !this.app.guest && !this.app.thirdParty && this.app.offered.includes(feature);
  }

  private mustOffer(feature: string): void {
    if (this.offers(feature)) return;
    throw new Refusal("feature_required", `Only the owner's Nexus app that offers ${feature} may answer this.`);
  }

  /** A tool asks an app: an open prompt when a person must act, and a `uiRequest` to an app that offers the feature. */
  private askApp(sessionId: string, ui: JsonObject): void {
    const { id = null, feature = null, command = null, args = null, summary = null, waitMs } = ui;
    const event = {
      kind: "approval",
      requestId: id,
      toolUseId: null,
      tool: command,
      input: args,
      description: summary,
      suggestions: [],
      feature,
    };
    if (opensPrompt(ui)) this.happen({ session: sessionId, event });
    const request = { id, session: sessionId, feature, command, args };
    this.uiWaits.push({ session: sessionId, request, deadline: this.clock + Number(waitMs ?? 600_000) });
    this.each(() => this.sendRequest(request));
  }

  private sendRequest(request: JsonObject): void {
    if (this.offers(String(request.feature))) this.push({ frame: { event: "uiRequest", payload: request } });
  }

  /** The app did the work. The answer goes to the engine only: the event that closes the prompt does not hold it. */
  private answerRequest(args: JsonObject, after: (() => void)[]): JsonObject {
    const wait = this.uiWaits.find(({ request }) => request.id === args.request);
    if (!wait) throw new Refusal("prompt_not_open", `Request ${String(args.request)} is not open.`, "request");
    this.mustOffer(String(wait.request.feature));
    this.uiWaits = this.uiWaits.filter((other) => other !== wait);
    const failed = typeof args.error === "string";
    after.push(() => this.closeRequest(wait, failed ? "deny" : "allow", failed ? "ui_failed" : null));
    return {};
  }

  private closeRequest({ session, request }: UiWait, decision: string, message: string | null): void {
    if (!opensPrompt(request)) return;
    const event = { kind: "approvalResolved", requestId: request.id ?? null, decision, message };
    this.happen({ session, event });
  }

  /** Closes the prompts whose tool waited long enough. The tool gets `ui_unavailable`. */
  private endUiWaits(): void {
    const ended = this.uiWaits.filter((wait) => wait.deadline <= this.clock);
    this.uiWaits = this.uiWaits.filter((wait) => wait.deadline > this.clock);
    for (const wait of ended) this.closeRequest(wait, "deny", "ui_unavailable");
  }

  /** Refuses a name that is none, or that a session other than `own` has. */
  private checkName(name: string, own: string): void {
    if (!NAME.test(name)) throw new Refusal("invalid_request", `${name} is not a session name.`, "name");
    for (const [id, { row }] of this.sessions) {
      if (id === own || String(row.name ?? "").toLowerCase() !== name.toLowerCase()) continue;
      throw new Refusal("name_taken", `${name} is another session's name.`, "name");
    }
  }

  /**
   * Continues each session whose plan's usage limit has reset, when it is set to: with the message a person would send.
   * No person did, so `actedAt` stays.
   */
  private continueAtResets(): void {
    for (const [id, session] of this.sessions) {
      const limited = session.row.limited as JsonObject | undefined;
      if (limited?.scheduled !== true || Date.parse(String(limited.resetsAt)) > START_MS + this.clock) continue;
      delete session.row.limited;
      const turn = `tu_${this.turnCounter++}`;
      this.happen({ session: id, event: { kind: "user", text: CONTINUE } });
      this.happen({ session: id, turn, event: { kind: "turnStart", turnId: turn } });
    }
  }

  /** Stops the turn that runs. What its answer said so far stays. */
  private interrupt(sessionId: string): void {
    const session = this.sessions.get(sessionId);
    if (!session?.running) return;
    const turn = session.running;
    for (const [id, { kind = "text", text }] of [...session.partials]) {
      this.happen({ session: sessionId, turn, event: { kind, id, text, parent: null } });
    }
    const event = { kind: "turnEnd", turnId: turn, status: "interrupted", costUsd: null, durationMs: 0, error: null };
    this.happen({ session: sessionId, turn, event });
  }

  /** Starts the first message that waits and is not held, when no turn runs. */
  private runQueue(sessionId: string): void {
    const session = this.sessions.get(sessionId);
    const next = session?.queue.find((queued) => !isHeld(queued));
    if (!session || session.running || isOffline(session) || !next) return;
    session.queue = session.queue.filter((queued) => queued !== next);
    this.happen({ session: sessionId, event: { kind: "user", text: next.text } });
    this.happen({ session: sessionId, turn: next.id, event: { kind: "turnStart", turnId: next.id } });
  }

  /** The rows a list's filter takes, as the server sends them. */
  private rows(filter: JsonObject): JsonObject[] {
    const shown = [...this.sessions.values()].filter((session) => this.shows(session));
    const row = (session: Session) => {
      const details = filter.details === true ? session.row.details : undefined;
      return details === undefined ? this.row(session) : { ...this.row(session), details };
    };
    return shown.map(row).filter((row) => listed(row, filter) && this.isWithin(row.id, filter.within));
  }

  /** Whether the session is `top`, or below it. Without `top`, every session is. */
  private isWithin(id: Json | undefined, top: Json | undefined): boolean {
    if (top === undefined) return true;
    const seen = new Set<Json | undefined>();
    for (let at = id; typeof at === "string" && !seen.has(at); at = this.sessions.get(at)?.row.parent) {
      if (at === top) return true;
      seen.add(at);
    }
    return false;
  }

  private remove(sessionId: string): void {
    this.sessions.delete(sessionId);
    this.uiWaits = this.uiWaits.filter((wait) => wait.session !== sessionId);
    this.endWatches(sessionId, () => true, new Refusal("session_deleted", `Session ${sessionId} was deleted.`));
  }

  private archive(ids: string[], archived: boolean): void {
    for (const id of ids) this.session(id).row.archived = archived;
  }

  /** The agent of a session runs an app action. */
  private runs(sessionId: string, { action, args }: JsonObject): void {
    const { asks } = this.session(sessionId);
    const { session_id: target, session_ids: targets } = args as { session_id?: string; session_ids?: string[] };
    this.askCounter += 1;
    if (action === "session.delete" && target !== undefined) {
      const question = `Delete “${String(this.session(target).row.title)}”?`;
      const asked = { action, question, detail: "Its transcript goes for good." };
      asks.asks({ id: `r_${this.askCounter}`, kind: "runAction", action: asked }, target);
      return;
    }
    const ids = targets ?? [];
    this.archive(ids, true);
    const text = asks.archived(`u_${this.askCounter}`, ids, this.clock, (clock) => new Date(START_MS + clock).toISOString());
    this.happen({ session: sessionId, event: { kind: "notice", text: `App action session.archive: ${text} (${ids.join(", ")}).` } });
  }

  /** Sends each watch what changed since its last push: the messages that wait, what an agent asks for, and the list. */
  private sendChanges(): void {
    this.sendQueues();
    this.sendAsks();
    this.sendLists();
    this.sendProjects();
    this.sendSchedules();
    this.sendNotes();
    this.sendEngineUpdate();
  }

  /** The connection is one of the owner's Nexus apps. */
  private nexusApp(): boolean {
    return !this.app.guest && !this.app.thirdParty;
  }

  private sendProjects(): void {
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "projects") continue;
        const now = this.projects.now(this.nexusApp());
        const change = projectsChange(follows.told, now, false);
        follows.told = now;
        if (change) this.sendTo(sub, "projectsChanged", change);
      }
    });
  }

  private sendSchedules(): void {
    const now = this.schedules.list();
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "schedules") continue;
        const change = schedulesChange(follows.told, now);
        follows.told = now;
        if (change) this.sendTo(sub, "schedulesChanged", change);
      }
    });
  }

  private sendNotes(): void {
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "notes") continue;
        const now = this.memory.told();
        const change = notesChange(follows.told, now);
        follows.told = now;
        if (change) this.sendTo(sub, "sharedMemoryChanged", change);
      }
    });
  }

  private sendEngineUpdate(): void {
    const now = updateWaitsFor(this.sessions, this.agents.list().agents as JsonObject[]);
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "engineUpdate" || follows.told === JSON.stringify(now)) continue;
        follows.told = JSON.stringify(now);
        this.sendTo(sub, "engineUpdateChanged", now);
      }
    });
  }

  private sendQueues(): void {
    this.each(() => {
      for (const [sub, { session, follows }] of [...this.app.watches]) {
        const queue = follows.kind === "events" && this.sessions.get(session)?.queue.map(said);
        if (!queue || follows.queue === JSON.stringify(queue)) continue;
        follows.queue = JSON.stringify(queue);
        this.sendTo(sub, "sessionQueue", { session, queue });
      }
    });
  }

  private changeMachine(args: JsonObject, after: (() => void)[]): JsonObject {
    const later = (ms: number) => new Date(START_MS + this.clock + ms).toISOString();
    const { machine, changed } = this.machines.change(args, this.now(), later);
    const payload = { reset: false, more: false, rows: [machine], removed: [] };
    if (changed) {
      after.push(() =>
        this.each(() => {
          for (const [sub, { follows }] of [...this.app.watches]) {
            if (follows.kind === "machines") this.sendTo(sub, "machinesChanged", payload);
          }
        }),
      );
    }
    return { machine };
  }

  /** The agents changed: each watch on them gets them all. */
  private tellAgents(): void {
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind === "agents") this.sendTo(sub, "agentsChanged", this.agents.list());
      }
    });
  }

  private sendAsks(): void {
    this.each(() => {
      for (const [sub, { session, follows }] of [...this.app.watches]) {
        const asks = follows.kind === "events" && this.sessions.get(session)?.asks.now;
        if (!asks || follows.asks === JSON.stringify(asks)) continue;
        follows.asks = JSON.stringify(asks);
        this.sendTo(sub, "sessionRequests", { session, ...asks });
      }
    });
  }

  private sendLists(): void {
    this.each(() => {
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "sessions") continue;
        const change = listChange(follows, this.rows(follows.filter));
        if (change) this.sendTo(sub, "sessionsChanged", change);
      }
      for (const [sub, { session, follows }] of [...this.app.watches]) {
        const of = follows.kind === "terminals" && this.sessions.get(session);
        if (!of || follows.kind !== "terminals") continue;
        const rows = this.terminalPage(of, {}).terminals as JsonObject[];
        const now = withoutHead(rows);
        const terminals = rows.filter(({ id }) => follows.sent.get(String(id)) !== now.get(String(id)));
        const removed = [...follows.sent.keys()].filter((id) => !now.has(id));
        follows.sent = now;
        if (terminals.length === 0 && removed.length === 0) continue;
        this.sendTo(sub, "terminalsChanged", { session, reset: false, more: false, terminals, removed });
      }
      for (const [sub, { follows }] of [...this.app.watches]) {
        if (follows.kind !== "pullRequests") continue;
        const now = this.codeHost.watched(this.sessions);
        for (const { event, payload } of watchPushes(follows.sent, now)) this.sendTo(sub, event, payload);
        follows.sent = now;
      }
    });
  }

  private watch(args: JsonObject, after: (() => void)[]): JsonObject {
    const sessionId = String(args.session);
    const session = this.session(sessionId);
    const from = this.after(session, args.after);
    const sub = this.newSub();
    const head = session.events.length;
    after.push(() => {
      const queue = session.queue.map(said);
      const asks = session.asks.now;
      const follows = { kind: "events" as const, queue: JSON.stringify(queue), asks: JSON.stringify(asks) };
      this.app.watches.set(sub, { session: sessionId, follows, read: from });
      const events = session.events.slice(from);
      for (let start = 0; start < events.length; start += 100) {
        const page = events.slice(start, start + 100);
        const frame = { event: "sessionEvents", sub, payload: { session: sessionId, events: page } };
        this.push({ frame, sub, seq: Number(page[page.length - 1]?.seq) });
      }
      const live = {
        session: sessionId,
        head,
        partials: [...session.partials].map(([id, partial]) => ({ id, ...partial })),
        prompts: [...session.prompts.values()] as unknown as Json[],
        turn: this.current(session),
        queue,
        ...asks,
        ...first(session),
      };
      this.push({ frame: { event: "sessionLive", sub, payload: live }, sub });
    });
    return { sub, head };
  }

  /** The next subscription's number, when the connection may have one more. */
  private newSub(): number {
    if (this.app.watches.size >= this.limits.subscriptions) throw new Refusal("subscription_limit", "Too many subscriptions.");
    return this.app.nextSub++;
  }

  // The workspace and the terminals.

  private readWorkspace(name: string, args: JsonObject, after: (() => void)[]): JsonObject {
    const session = this.session(args.session);
    const sessionId = String(args.session);
    const { workspace } = session;
    const { limits } = this;
    const { guest } = this.app;
    switch (name) {
      case "listSessionFiles": {
        const path = String(args.path ?? "");
        const entries = args.recursive === true ? workspace.listAll(path, guest) : workspace.list(path, guest);
        const { items, next } = page(entries, args, limits.folderEntries);
        return { entries: items, ...next };
      }
      case "searchSessionFiles": {
        const { query, by, path = "", caseSensitive = false } = args;
        const found = workspace.search(String(query), String(by), String(path), caseSensitive === true, guest);
        const { items, next } = page(found, args, limits.searchMatches);
        return { matches: items, ...next };
      }
      case "readSessionFile":
      case "readSessionOutput": {
        const length = Math.min(Math.max(Number(args.length ?? limits.fileBytes), 1), limits.fileBytes);
        const [path, offset] = [String(args.path), Number(args.offset ?? 0)];
        if (name === "readSessionOutput") return workspace.readOutput(path, offset, length);
        return workspace.read(path, offset, length, guest);
      }
      case "getSessionChanges": {
        this.knownTurn(sessionId, args.against);
        const files = workspace.changes(askOf(args), guest);
        const { items, next } = page(files, args, limits.changedFiles);
        return { files: items, total: total(files), ...next };
      }
      case "getSessionDiff":
        this.knownTurn(sessionId, args.against);
        return workspace.diff(String(args.path), askOf(args), guest, limits.diffBytes);
      case "listSessionDiffs":
        this.knownTurn(sessionId, args.against);
        return workspace.diffs(args, guest, { files: limits.changedFiles, bytes: limits.diffBytes });
      case "watchSessionChanges": {
        this.knownTurn(sessionId, args.against);
        const ask = askOf(args);
        workspace.changes(ask, guest);
        const sub = this.newSub();
        after.push(() => {
          this.app.watches.set(sub, { session: sessionId, follows: { kind: "changes", ask, sent: "" }, read: 0 });
          this.changed(sessionId);
        });
        return { sub };
      }
      case "getSessionGit":
        return workspace.git(repoOf(args), guest);
      case "listTerminals":
        return this.terminalPage(session, args);
      case "listAgentInputs": {
        const { agentInputs } = this.terminal(session, args.terminal);
        return { inputs: agentInputs.map((text) => ({ text })), truncated: false };
      }
      case "watchTerminal": {
        const terminal = this.terminal(session, args.terminal);
        const from = Number(args.after ?? 0);
        if (from > terminal.head) {
          throw new Refusal("invalid_request", `after is past the last byte, ${terminal.head}.`, "after");
        }
        const sub = this.newSub();
        const { head } = terminal;
        after.push(() => {
          this.app.watches.set(sub, { session: sessionId, follows: { kind: "terminal", terminal: terminal.id }, read: 0 });
          for (const payload of terminal.output(from, limits.terminalOutputBytes)) {
            if (!this.sendTo(sub, "terminalOutput", payload)) return;
          }
          if (!terminal.isOpen) this.endTerminalWatch(sub, terminal.exit());
        });
        return { sub, head };
      }
      default:
        throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
    }
  }

  private changeWorkspace(name: string, session: Session, args: JsonObject, after: (() => void)[]): JsonObject {
    const sessionId = String(args.session);
    const { limits } = this;
    switch (name) {
      case "deleteSessionFile":
        session.workspace.delete(String(args.path), args.baseSha256);
        after.push(() => this.changed(sessionId));
        return {};
      case "writeSessionFile": {
        if (args.encoding !== "utf8" && args.encoding !== "base64") {
          throw new Refusal("invalid_request", "encoding is utf8 or base64.", "encoding");
        }
        const content = String(args.content);
        const bytes = args.encoding === "utf8" ? new TextEncoder().encode(content) : decode(content, "content");
        const sha256 = session.workspace.write(String(args.path), bytes, args.baseSha256, limits.fileBytes);
        after.push(() => this.changed(sessionId));
        return { sha256, size: bytes.length };
      }
      case "runSessionGit": {
        session.workspace.runGit(args.action as JsonObject, repoOf(args), this.now());
        after.push(() => this.changed(sessionId));
        return session.workspace.git(repoOf(args), false);
      }
      // The fake's git has no remote.
      case "openSessionPullRequest": {
        const output = "Only a session with its own branch opens a pull request.";
        throw new Refusal("git_failed", "Git refused the action.", undefined, { output });
      }
      case "openTerminal": {
        if (session.terminals.filter((terminal) => terminal.isOpen).length >= limits.terminals) {
          throw new Refusal("terminal_limit", "The session has too many open terminals.");
        }
        const id = `tm_${this.terminalCounter++}`;
        const kind = args.shared === true ? "command" : "shell";
        const terminal = new FakeTerminal(id, kind, "running", Number(args.cols), Number(args.rows), this.now());
        session.terminals.push(terminal.opened(args.command));
        return { terminal: terminal.view() };
      }
      case "writeTerminal": {
        const bytes = decode(String(args.data), "data");
        const terminal = this.terminal(session, args.terminal).running();
        if (bytes.length > limits.terminalWriteBytes) {
          throw new Refusal("invalid_request", `A write holds at most ${limits.terminalWriteBytes} bytes.`, "data");
        }
        after.push(() => this.print(sessionId, terminal, bytes));
        return {};
      }
      case "resizeTerminal":
        this.terminal(session, args.terminal).running().resize(Number(args.cols), Number(args.rows));
        return {};
      case "closeTerminal": {
        const terminal = this.terminal(session, args.terminal);
        if (terminal.isEndedCommand) {
          terminal.offTheList = true;
          return {};
        }
        terminal.end("interrupted", this.now());
        session.terminals = session.terminals.filter((other) => other !== terminal);
        after.push(() => this.exited(sessionId, terminal));
        return {};
      }
      case "changeTerminal": {
        const terminal = this.terminal(session, args.terminal);
        const change = args.change as JsonObject;
        if (change.kind === "askAgain") {
          const again = terminal.askAgain(`tm_${this.terminalCounter++}`, change.command, this.now());
          session.terminals.push(again);
          return { terminal: again.view() };
        }
        terminal.change(change, this.now());
        if (!terminal.isOpen) after.push(() => this.exited(sessionId, terminal));
        return { terminal: terminal.view() };
      }
      default:
        throw new Refusal("unknown_call", `The fake server does not offer ${name}.`);
    }
  }

  /** The first page has every open terminal. Each page has the newest commands that ended before its cursor. */
  private terminalPage({ terminals }: Session, { cursor, limit }: JsonObject): JsonObject {
    const older = cursor === undefined ? terminals.length : terminals.findIndex(({ id }) => id === cursor);
    if (older < 0) throw new Refusal("invalid_request", "cursor is not from an earlier page.", "cursor");
    const listed = terminals.slice(0, older).filter(({ offTheList }) => !offTheList);
    const ended = listed.filter(({ isEndedCommand }) => isEndedCommand);
    const most = Math.min(Math.max(Number(limit ?? COMMANDS), 1), COMMANDS);
    const page = ended.slice(-most);
    const shown = listed.filter((one) => (one.isEndedCommand ? page.includes(one) : cursor === undefined));
    const answer: JsonObject = { terminals: shown.map((terminal) => terminal.view()) };
    if (page.length < ended.length) answer.next = page[0]!.id;
    return answer;
  }

  private terminal(session: Session, id: Json | undefined): FakeTerminal {
    const terminal = session.terminals.find((other) => other.id === id);
    if (!terminal) throw new Refusal("terminal_not_found", `No terminal ${String(id)} in this session.`, "terminal");
    return terminal;
  }

  /** The fake compares with the last commit when `against` names a turn, but the turn must exist. */
  private knownTurn(sessionId: string, against: Json | undefined): void {
    const { kind, turn } = against as JsonObject;
    if (kind === "turn") this.turnPage(sessionId, turn, 0);
  }

  /** What a scenario makes the engine do in a session, other than store an event. */
  private act(emit: JsonObject): void {
    const session = this.session(emit.session);
    const sessionId = String(emit.session);
    const { file, print, exit, ui, request, runs } = emit as { [key: string]: JsonObject | undefined };
    if (file) {
      session.workspace.agentWrites(String(file.path), typeof file.text === "string" ? file.text : undefined);
      this.changed(sessionId);
    } else if (print) {
      const { base64, text } = print;
      const bytes = typeof base64 === "string" ? decode(base64, "base64") : new TextEncoder().encode(String(text));
      this.print(sessionId, this.terminal(session, print.terminal), bytes);
    } else if (exit) {
      const terminal = this.terminal(session, exit.terminal);
      const code = typeof exit.exitCode === "number" ? exit.exitCode : undefined;
      terminal.end(code === 0 ? "completed" : "failed", this.now(), code);
      this.exited(sessionId, terminal);
    } else if (ui) this.askApp(sessionId, ui);
    else if (request) session.asks.asks(request);
    else if (runs) this.runs(sessionId, runs);
  }

  /** Sends the list of changes to each watch whose list differs now, or whose folder has another state of git. */
  private changed(sessionId: string): void {
    this.each(() => this.changedHere(sessionId));
  }

  private changedHere(sessionId: string): void {
    const { workspace } = this.session(sessionId);
    const size = Math.max(this.limits.changedFiles, 1);
    for (const [sub, watch] of [...this.app.watches]) {
      if (watch.session !== sessionId || watch.follows.kind !== "changes") continue;
      const files = workspace.changes(watch.follows.ask, this.app.guest);
      const pages = Math.max(Math.ceil(files.length / size), 1);
      const { branch, branches, commits } = workspace.git(watch.follows.ask.repo, this.app.guest);
      const now = JSON.stringify([files, branch, branches, commits]);
      if (watch.follows.sent === now) continue;
      watch.follows.sent = now;
      for (let index = 0; index < pages; index += 1) {
        const items = files.slice(index * size, (index + 1) * size);
        const place = { reset: index === 0, more: index + 1 < pages };
        const payload = { session: sessionId, ...place, files: items, total: total(files) };
        if (!this.sendTo(sub, "sessionChanges", payload)) break;
      }
    }
  }

  private print(sessionId: string, terminal: FakeTerminal, bytes: Uint8Array): void {
    const before = terminal.head;
    terminal.print(bytes, this.limits.terminalKeptBytes);
    const output = terminal.output(before, this.limits.terminalOutputBytes);
    this.each(() => {
      for (const sub of this.terminalWatches(sessionId, terminal)) {
        output.every((payload) => this.sendTo(sub, "terminalOutput", payload));
      }
    });
  }

  private exited(sessionId: string, terminal: FakeTerminal): void {
    this.each(() => {
      for (const sub of this.terminalWatches(sessionId, terminal)) this.endTerminalWatch(sub, terminal.exit());
    });
  }

  private terminalWatches(sessionId: string, terminal: FakeTerminal): number[] {
    const watches = [...this.app.watches].filter(
      ([, { session, follows }]) =>
        session === sessionId && follows.kind === "terminal" && follows.terminal === terminal.id,
    );
    return watches.map(([sub]) => sub);
  }

  private endTerminalWatch(sub: number, exit: JsonObject): void {
    if (this.sendTo(sub, "terminalExit", exit)) this.app.watches.delete(sub);
  }

  /** A turn as `getTurn` answers it, with one page of its result's text from `offset`, in UTF-16 units. */
  private turnPage(sessionId: Json | undefined, turnId: Json | undefined, offset: Json | undefined): JsonObject {
    const turn = turnOf(this.session(sessionId), String(turnId));
    if (!turn) throw new Refusal("turn_not_found", `No turn ${String(turnId)} in this session.`, "turn");
    const answer = { ...turn } as unknown as JsonObject;
    const text = turn.result?.text;
    if (typeof text === "string") {
      // The second half of a surrogate pair: a page neither starts nor ends before it.
      const inside = (at: number) => /[\uDC00-\uDFFF]/.test(text.charAt(at));
      const start = typeof offset === "number" ? offset : 0;
      if (start > text.length || inside(start)) {
        throw new Refusal("invalid_request", "offset is not a nextOffset of this text.", "offset");
      }
      let end = Math.min(start + this.limits.turnTextUnits, text.length);
      // Never an empty page: a limit of one unit still gives the whole character.
      if (inside(end)) end += end - start > 1 ? -1 : 1;
      const nextOffset = end < text.length ? end : null;
      answer.result = { ...turn.result, text: text.slice(start, end), textLength: text.length, nextOffset };
    }
    return answer;
  }

  /** Holds a `getTurn` with `waitMs` while its turn is queued or running. False: answer it now. */
  private waitForTurn(id: number, args: JsonObject): boolean {
    const wait = Math.min(typeof args.waitMs === "number" ? args.waitMs : 0, this.limits.turnWaitMs);
    const state = turnOf(this.sessions.get(String(args.session)), String(args.turn))?.state;
    if (wait === 0 || (state !== "queued" && state !== "running")) return false;
    const offset = typeof args.offset === "number" ? args.offset : 0;
    this.app.waits.push({ id, session: String(args.session), turn: String(args.turn), offset, deadline: this.clock + wait });
    return true;
  }

  /** Answers the waiting `getTurn` calls that `done` picks, with the turn as it is now. */
  private answerWaits(done: (wait: Waiting) => boolean): void {
    this.each(() => {
      const ready = this.app.waits.filter(done);
      this.app.waits = this.app.waits.filter((wait) => !done(wait));
      for (const wait of ready) {
        const answer = Refusal.answer(() => this.turnPage(wait.session, wait.turn, wait.offset));
        this.push({ frame: { id: wait.id, ...answer } });
      }
    });
  }

  private after(session: Session, after: Json | undefined): number {
    const from = typeof after === "number" ? after : 0;
    if (from > session.events.length) {
      throw new Refusal("seq_ahead", `after is past the last seq, ${session.events.length}.`, "after");
    }
    return from;
  }

  private session(id: Json | undefined): Session {
    const session = this.sessions.get(String(id));
    if (!session) throw noSession(id);
    return session;
  }

  private row(session: Session): JsonObject {
    // Only a list that asks for them has them.
    const { details: _, ...row } = session.row;
    return { ...row, busy: session.running !== undefined, openPrompts: session.prompts.size, queued: session.queue.length };
  }

  private current(session: Session): JsonObject | null {
    const turn = session.running ? session.turns.get(session.running) : undefined;
    return turn ? ({ ...turn } as unknown as JsonObject) : null;
  }

  // The engine.

  /** Stores an event with the next seq, and applies it to the session's prompts, turns and partials. */
  private store(session: Session, event: JsonObject, turn?: string): JsonObject {
    const at = this.now();
    const seq = session.events.length + 1;
    const explained = explains(session, event);
    const turnId = turn ?? explained ?? (event.kind === "turnStart" ? String(event.turnId) : session.running);
    const stored: JsonObject = { seq, at, event };
    if (turnId) stored.turn = turnId;
    // A chat is kept as messages: the question is one, and the whole answer is the next. A tool that only started is in
    // none yet.
    const started = event.kind === "tool" && Object.keys(event.input ?? {}).length === 0;
    if (session.row.kind === "chat" && event.turnId === undefined && !started) {
      stored.messageId = `msg_${event.kind !== "user" && turnId ? turnId : seq}`;
    }
    session.events.push(stored);
    if (event.kind === "turnEnd" || event.kind === "approval") session.row.attentionAt = at;
    switch (event.kind) {
      case "turnStart": {
        const id = String(event.turnId);
        session.turns.set(id, { id, state: "running", startedAt: at });
        session.running = id;
        session.queue = session.queue.filter((queued) => queued.id !== id);
        delete session.row.background;
        delete session.row.lastTurn;
        relist(session, { settled: false });
        break;
      }
      case "turnEnd": {
        const id = String(event.turnId);
        const status = String(event.status);
        const state = status === "completed" ? "done" : status === "interrupted" ? "interrupted" : "failed";
        const result: JsonObject = { text: session.lastText.get(id) ?? null };
        if (typeof event.costUsd === "number") result.costUsd = event.costUsd;
        session.turns.set(id, { ...session.turns.get(id), id, state, endedAt: at, result });
        const last: JsonObject = { state };
        if (state === "failed" && typeof event.error === "string") last.error = event.error;
        session.row.lastTurn = last;
        if (session.running === id) session.running = undefined;
        break;
      }
      case "thinking":
        session.partials.delete(String(event.id));
        break;
      case "text":
        session.partials.delete(String(event.id));
        if (turnId && (event.parent === null || event.parent === undefined)) {
          session.lastText.set(turnId, String(event.text));
        }
        break;
      case "approval":
        session.prompts.set(String(event.requestId), {
          requestId: String(event.requestId),
          kind: "approval",
          summary: String(event.description ?? event.tool ?? ""),
          options: [
            { decision: "allow", label: "Allow" },
            { decision: "allowSession", label: "Allow for this session" },
            { decision: "deny", label: "Deny" },
          ],
          ...(event.tool === QUESTION_TOOL
            ? {
                kind: "question",
                options: [{ decision: "allow", label: "Answer" }, { decision: "deny", label: "Deny" }],
                questions: questionsOf(event.input),
              }
            : {}),
          ...(typeof event.feature === "string"
            ? { kind: "ui", feature: event.feature, options: [{ decision: "deny", label: "Deny" }] }
            : {}),
        });
        relist(session, { snoozedUntil: undefined });
        break;
      case "modeChanged":
        session.row.mode = String(event.mode);
        break;
      case "approvalResolved":
        session.prompts.delete(String(event.requestId));
        break;
    }
    return stored;
  }
}
