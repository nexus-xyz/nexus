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

export type ActionTier = "read" | "reversible" | "confirm" | (string & {});

/** An agent the person can pick, and its models. */
export type AgentModels = {
  /** The agent's id, such as `claude`. */
  agent: string;
  name: string;
  models: Model[];
};

export type AnswerSessionPromptArgs = {
  session: string;
  requestId: string;
  decision: Decision;
  /** Words for the agent, such as why the person said no. */
  message?: string | null;
  idempotencyKey: string;
};

export type AnswerUiRequestArgs = {
  /** The `uiRequest`'s `id`. */
  request: string;
  answer?: unknown;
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

/** Who the connection acts for, and when its token ends. */
export type Auth = {
  person: string;
  org?: string | null;
  /** Call `refreshAuth` before then. At expiry, Gateway closes with code 4001. */
  expiresAt?: Time | null;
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

/** One call. Missing `args` means `{}`. */
export type Call = {
  id: number;
  /** An operation's name, such as `sendSessionMessage`. */
  call: string;
  args?: {
    [key: string]: unknown;
  };
};

export type ChangeQueuedMessageArgs = {
  session: string;
  /** The queued message: its `turn` from `sendSessionMessage`. */
  message: string;
  change: QueueChange;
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
  /** A Gateway token, or the engine's token from its token file. Never in the URL. */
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
  idempotencyKey: string;
};

export type CreateSessionAnswer = {
  row: SessionRow;
  /** The first message's turn, when there was one. */
  turn?: string | null;
};

export type CreateSessionArgs = {
  /** Where to run it. Absent: the server's default (Gateway: a cloud machine; an engine: itself). */
  where?: Place | null;
  project?: string | null;
  /** A repository to work in, such as `github.com/acme/app`. */
  repository?: string | null;
  agent: string;
  model?: string | null;
  /** The first message. */
  text?: string | null;
  idempotencyKey: string;
};

export type Decision = "allow" | "allowSession" | "allowAlways" | "deny" | (string & {});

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
};

/** No fields: `{}`. */
export type Empty = Record<string, unknown>;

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

export type Feature = "sessions" | "account" | "actions" | "browser" | "secret" | "window" | "consent" | "workspace" | "terminals" | (string & {});

export type GetSessionAnswer = {
  row: SessionRow;
  prompts: OpenPrompt[];
  turn?: Turn | null;
};

export type GetTurnArgs = {
  session: string;
  turn: string;
  /** Where the page of `result.text` starts, in UTF-16 units: the last answer's `nextOffset`. Absent: 0. */
  offset?: number | null;
  /** Answer when the turn ends or this time passes, up to `limits.turnWaitMs`. Absent: answer now. */
  waitMs?: number | null;
};

/** The session that handed its work to another one, as it was then. */
export type HandoffFrom = {
  session: string;
  title: string;
  agent: string;
};

/** `lagged`: the server ended this subscription because the app fell behind. Watch again from `after`. */
export type Lagged = {
  /** The session, for a `watchSession` subscription. */
  session?: string | null;
  /** The last `seq` that reached the app on this `watchSession` subscription. A list watches again from the start. */
  after?: Seq | null;
};

/** A turn that the person's plan stopped at its usage limit. */
export type Limited = {
  /** When the limit resets. Absent: the agent did not say. */
  resetsAt?: Time | null;
  /** The session goes on by itself at `resetsAt`. `updateSession` changes it with `continueAtReset`. */
  scheduled: boolean;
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
};

export type ListAppActionsAnswer = {
  actions: AppAction[];
};

export type ListModelsAnswer = {
  agents: AgentModels[];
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

export type ListSessionsAnswer = {
  rows: SessionRow[];
  /** The cursor of the next page. Absent on the last page. */
  next?: string | null;
};

/** Which rows a list or a watch covers. Every filter is optional. */
export type ListSessionsArgs = {
  project?: string | null;
  /** Only rows in these states. */
  state?: SessionState[];
  /** `true`: only archived rows. `false`: only rows not archived. Absent: both. */
  archived?: boolean | null;
  /** The `next` of the page before. */
  cursor?: string | null;
  /** At most 200. */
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

/** One model of an agent. */
export type Model = {
  id: string;
  name: string;
  /** The agent's default model. */
  default?: boolean;
};

/**
 * A prompt that waits on a person. It opened with an `approval` event that carries the same `requestId`.
 * A `ui` prompt waits for an app that offers its `feature`.
 */
export type OpenPrompt = {
  requestId: string;
  kind: PromptKind;
  /** One line for a person, such as "Run `npm test`". */
  summary: string;
  /** The decisions the agent accepts. */
  options: PromptOption[];
  /** For a `ui` prompt: the app feature it waits for. Only an app that offers it can answer. */
  feature?: Feature | null;
};

/** An organization. */
export type Org = {
  id: string;
  name: string;
  /** Its handle in addresses, when it has one. */
  handle?: string | null;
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
  /** The machine, for a cloud or server session. */
  machine?: string | null;
};

export type PlaceKind = "cloud" | "local" | "server" | (string & {});

/** A project. On an engine, a local project is a folder. */
export type Project = {
  id: string;
  name: string;
  org?: string | null;
};

export type PromptKind = "approval" | "question" | "ui" | (string & {});

/** One decision a prompt accepts. */
export type PromptOption = {
  decision: Decision;
  /** For people. */
  label: string;
  /** The rule that `allowAlways` adds, when it adds one. */
  rule?: string | null;
};

/** A message the server sends on its own. A push of a subscription carries its `sub`. */
export type Push = {
  /** The push's name, such as `sessionEvents`. */
  event: string;
  sub?: number | null;
  payload: unknown;
};

/** What to do to a queued message. */
export type QueueChange = {
  kind: "edit";
  text: string;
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

export type RefreshAuthAnswer = {
  expiresAt?: Time | null;
};

export type RefreshAuthArgs = {
  token: string;
};

export type RewindSessionArgs = {
  session: string;
  /** The `user` event to go back to: its `seq`. */
  to: Seq;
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

export type SendSessionMessageAnswer = {
  /** The id the message's turn has, or will have. */
  turn: string;
  /** The message waits in the queue. */
  queued: boolean;
  /** Its place in the queue, from 1, when it waits. */
  position?: number | null;
};

export type SendSessionMessageArgs = {
  session: string;
  text: string;
  /** Attachments from `uploadAttachment`. */
  attachments?: string[];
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

export type SessionArgs = {
  session: string;
};

/** A command on one session, with no other argument. */
export type SessionCommandArgs = {
  session: string;
  idempotencyKey: string;
};

/** `sessionDelta`: streamed text of one item, before its final event. Deltas are never stored. */
export type SessionDelta = {
  session: string;
  delta: Delta;
};

/** `sessionEvents`: a page of stored events, in `seq` order with no gaps. */
export type SessionEvents = {
  session: string;
  events: StoredEvent[];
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
  /** The person's plan refused the last turn at its usage limit. Absent once they send a message. */
  limited?: Limited | null;
  /** What still runs after the turn ended. Absent while a turn runs, and when nothing does. */
  background?: Background | null;
  /** A wake-up the agent set for itself. */
  wake?: Wake | null;
  /** The session that handed its work to this one, as it was then. */
  handoffFrom?: HandoffFrom | null;
};

export type SessionState = "starting" | "running" | "stopped" | "failed" | (string & {});

/**
 * `sessionsChanged`: the first pushes carry `reset` and the whole list, in pages, with `more` until the last page.
 * Later pushes carry `rows` to add or replace and `removed` ids.
 */
export type SessionsChanged = {
  reset?: boolean;
  more?: boolean;
  rows?: SessionRow[];
  removed?: string[];
};

/** One stored event and its place in the session. */
export type StoredEvent = {
  seq: Seq;
  /** When the engine stored it. */
  at: Time;
  /** The turn it belongs to, when it is inside one. */
  turn?: string | null;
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

/** An RFC 3339 time in UTC, such as 2026-12-21T07:00:00Z. */
export type Time = string;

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
  /** The whole answer's length, in UTF-16 units. */
  textLength?: number | null;
  /** Call `getTurn` again with this `offset` for the next page. `null` on the last page. */
  nextOffset?: number | null;
  usage?: Usage | null;
  costUsd?: number | null;
};

export type TurnState = "queued" | "running" | "done" | "failed" | "interrupted" | (string & {});

/**
 * `uiRequest`: work that needs a screen and a person. One app that listed the feature gets it, and answers with
 * `answerUiRequest`.
 */
export type UiRequest = {
  id: string;
  feature: Feature;
  command: string;
  args?: unknown;
};

export type UndoAppActionArgs = {
  run: string;
  idempotencyKey: string;
};

export type UnwatchArgs = {
  sub: number;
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
  /** The attachment's id for `sendSessionMessage`, after the last chunk. */
  attachment?: string | null;
};

export type UploadAttachmentArgs = {
  session: string;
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

/** The answer to every `watch…` call: the new subscription's number. */
export type WatchAnswer = {
  sub: number;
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

/** Which rows a list or a watch covers. Every filter is optional. */
export type WatchSessionsArgs = {
  project?: string | null;
  /** Only rows in these states. */
  state?: SessionState[];
  /** `true`: only archived rows. `false`: only rows not archived. Absent: both. */
  archived?: boolean | null;
};

export type WhoamiAnswer = {
  person: Person;
  org?: Org | null;
};

/** Each operation's arguments and answer, by name. */
export interface Operations {

  ping: { args: Empty; answer: PingAnswer };

  refreshAuth: { args: RefreshAuthArgs; answer: RefreshAuthAnswer };

  unwatch: { args: UnwatchArgs; answer: Empty };

  whoami: { args: Empty; answer: WhoamiAnswer };

  listOrgs: { args: Empty; answer: ListOrgsAnswer };

  listProjects: { args: ListProjectsArgs; answer: ListProjectsAnswer };

  watchAccount: { args: Empty; answer: WatchAnswer };

  listSessions: { args: ListSessionsArgs; answer: ListSessionsAnswer };

  watchSessions: { args: WatchSessionsArgs; answer: WatchAnswer };

  getSession: { args: SessionArgs; answer: GetSessionAnswer };

  listSessionEvents: { args: ListSessionEventsArgs; answer: ListSessionEventsAnswer };

  watchSession: { args: WatchSessionArgs; answer: WatchSessionAnswer };

  getTurn: { args: GetTurnArgs; answer: Turn };

  listModels: { args: Empty; answer: ListModelsAnswer };

  sendSessionMessage: { args: SendSessionMessageArgs; answer: SendSessionMessageAnswer };

  changeQueuedMessage: { args: ChangeQueuedMessageArgs; answer: Empty };

  answerSessionPrompt: { args: AnswerSessionPromptArgs; answer: Empty };

  interruptSession: { args: SessionCommandArgs; answer: Empty };

  configureSession: { args: ConfigureSessionArgs; answer: RowAnswer };

  rewindSession: { args: RewindSessionArgs; answer: Empty };

  uploadAttachment: { args: UploadAttachmentArgs; answer: UploadAttachmentAnswer };

  createSession: { args: CreateSessionArgs; answer: CreateSessionAnswer };

  stopSession: { args: SessionCommandArgs; answer: Empty };

  updateSession: { args: UpdateSessionArgs; answer: RowAnswer };

  deleteSession: { args: SessionCommandArgs; answer: Empty };

  listAppActions: { args: Empty; answer: ListAppActionsAnswer };

  runAppAction: { args: RunAppActionArgs; answer: RunAppActionAnswer };

  undoAppAction: { args: UndoAppActionArgs; answer: Empty };

  answerUiRequest: { args: AnswerUiRequestArgs; answer: Empty };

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
  }
] as const;

/** Each push's payload, by event name. */
export interface Pushes {

  sessionEvents: SessionEvents;

  sessionLive: SessionLive;

  sessionDelta: SessionDelta;

  lagged: Lagged;

  subscriptionEnded: SubscriptionEnded;

  sessionsChanged: SessionsChanged;

  accountChanged: AccountChanged;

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
    "code": "start_refused",
    "type": "invalid_request_error",
    "meaning": "The caller may not use this value for a new session. `param` names the field."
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
    "code": "access_revoked",
    "type": "permission_error",
    "meaning": "The person lost access to the session. It ends a subscription."
  },
  {
    "code": "session_deleted",
    "type": "not_found",
    "meaning": "The session was deleted. It ends a subscription."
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
    "meaning": "The session lives on a person's computer. Gateway does not serve it."
  },
  {
    "code": "session_ended",
    "type": "invalid_request_error",
    "meaning": "The session stopped or failed. It takes no more commands."
  },
  {
    "code": "host_offline",
    "type": "server_error",
    "meaning": "Gateway cannot reach the session's machine now."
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
