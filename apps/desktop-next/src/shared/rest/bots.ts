import { defineLater } from './api'

// Bots: their shapes and their calls. `bots/calls.ts` makes the calls, and loads with the first of them.

export type PauseReason = 'owner' | 'admin' | 'quota' | 'kill_switch' | 'owner_left' | 'source_removed' | 'unknown'
/** What a bot may send without asking. */
export type Trust = 'never' | 'ask_first' | 'replies' | 'trusted' | 'unknown'
export type BotPays = 'plan' | 'credits' | 'api_key' | 'unknown'
/** Where a new bot's turns run: Nexus's cloud, or its owner's computer. */
export type RunsOn = 'cloud' | 'local'
export interface Bot {
  id: string
  /** The person's own Nexus. */
  nexus: boolean
  name: string
  job: string
  /** What it said first, when it was made. */
  greeting?: string
  avatar: string
  owner: 'person' | 'company' | 'unknown'
  agent: string
  model?: string
  effort?: string
  fast: boolean
  pays?: BotPays
  /** `local`: its turns run in the desktop app of its owner, on their computer. */
  runsOn: 'cloud' | 'byoc' | 'local' | 'unknown'
  projects: string[]
  /** Who sees it: the members of its projects, or its owner only. */
  audience?: 'projects' | 'private' | 'unknown'
  trust: Trust
  runsPerHour?: number
  paused: boolean
  pausedReason: PauseReason
}
export type RunStatus = 'queued' | 'running' | 'done' | 'failed' | 'needs_decision' | 'cancelled' | 'expired' | 'unknown'
export type RunSource = 'time' | 'github' | 'slack' | 'linear' | 'webhook' | 'mention' | 'chat' | 'bot' | 'manual' | 'unknown'
export interface RunReason {
  code: 'waiting_for_computer' | 'no_plan' | 'plan_unsupported' | 'plan_used_up' | 'budget_limit' | 'cloud_unavailable' | 'start_failed' | 'delivery_uncertain' | 'history_off' | 'unknown'
  until?: number
  level?: string
  limitMicros?: number
  errorCode?: string
}
export interface CardSession {
  id: string
  role: 'run' | 'worker' | 'unknown'
  attempt?: number
}
/** One turn of a bot that keeps a single conversation. All of its turns are in one session. */
export interface Turn {
  kind: 'message' | 'run_now' | 'event' | 'worker_end' | 'bot_message' | 'unknown'
  state: 'queued' | 'leased' | 'sending' | 'accepted' | 'stopping' | 'done' | 'failed' | 'stopped' | 'stopped_uncertain' | 'cancelled' | 'failed_before_accept' | 'unknown'
  /** Where its events are, from `start` to `end`, both in. No `start`: the machine has not taken it. */
  session?: string
  generation: number
  start?: number
  end?: number
  /** The bot had nothing to say. */
  quiet: boolean
  quietReason?: string
  /** What woke it: `time`, `github`, `slack`, `linear`, `webhook`, `bot`, `manual`, `worker`. */
  source: string
  /** The event's own kind, such as `pull_request.opened`, and what it says. */
  event?: string
  title?: string
  /** What came with it, as name and value. */
  fields: [string, string][]
  /** How many events of one trigger it took. */
  merged: number
  /** Where else its answer went, such as a Slack channel. */
  posted: string[]
  skipped: boolean
  /** While it waits: the trigger's events that go together. */
  group?: string
  /** The session whose end it is about, and the run that started that session. */
  worker?: { session: string; from: string; title?: string }
}
/** Why a run of such a bot had a session of its own. */
export type Alone = 'image' | 'start_failed' | 'generation_churn' | 'unknown'
export interface Conversation {
  session?: string
  generation: number
  /** Its machine waits for the owner's computer. */
  needsSignIn: boolean
}
export interface BotChat {
  /** The newest first. */
  runs: Run[]
  /** Undefined: each message starts a run with a session of its own. */
  conversation?: Conversation
}
export interface Run {
  id: string
  trigger?: string
  status: RunStatus
  attempt: number
  readOnly: boolean
  spendMicros: number
  outcome?: string
  queuedAt?: number
  startedAt?: number
  endedAt?: number
  source?: RunSource
  message?: string
  chat?: string
  sessions: CardSession[]
  reason?: RunReason
  turn?: Turn
  alone?: Alone
}
export interface RunPage {
  runs: Run[]
  next?: string
  /** Gateway pages by cursor. An older one sends the newest runs only. */
  cursor: boolean
}
export type TriggerKind = 'time' | 'github' | 'slack' | 'linear' | 'manual' | 'webhook' | 'mention'
export interface Schedule {
  everySeconds?: number
  cron?: string
  timezone: string
}
export interface TriggerRequest {
  kind: TriggerKind | 'unknown'
  prompt: string
  schedule?: Schedule
  filter?: Record<string, unknown>
  notify?: string
  reportTo?: string
  maxRunsPerDay?: number
  overlap?: string
  catchUp?: string
  allowedSenders?: string[]
  enabled?: boolean
}
export interface Trigger extends TriggerRequest {
  id: string
  allowedSenders: string[]
  enabled: boolean
  nextRunAt?: number
}
/** One event of a run's session. `body` null: Gateway did not keep it. */
export interface RunEvent {
  seq: number
  at: number
  body: Record<string, unknown> | null
}
export type RunSteps =
  /** Its machine or its agent starts. */
  | { kind: 'starting' }
  | { kind: 'read'; events: RunEvent[]; more: boolean }
  /** Another's session, or one whose machine keeps no history. */
  | { kind: 'closed'; why: 'refused' | 'history_off' }
export interface NewBot {
  name: string
  job: string
  greeting?: string
  owner: 'person' | 'company'
  agent: string
  avatar?: string
  model?: string
  effort?: string
  fast?: boolean
  pays?: 'plan' | 'credits'
  /** Left out: the cloud. */
  runsOn?: RunsOn
  projects: string[]
  audience?: 'projects' | 'private'
  /** Left out: the organization's limit. */
  trust?: Trust
}
/** `null` clears it: the agent's own. */
export interface BotChange {
  name?: string
  job?: string
  projects?: string[]
  audience?: 'projects' | 'private'
  trust?: Trust
  agent?: string
  model?: string | null
  effort?: string | null
  fast?: boolean
  pays?: 'plan' | 'credits'
  runsOn?: RunsOn
}
/** What a bot proposes to change of itself, from what its owner told it. An absent field stays as it is. */
export interface SetupChange {
  instructions?: string
  /** Every project it works in from then on. */
  projects?: string[]
  /** An empty `timezone`: the person's own. */
  add: Trigger[]
  /** The ids of triggers that go. */
  remove: string[]
  /** Services it needs that are not connected. */
  connect: string[]
  /** It holds something that this app can't show. */
  more: boolean
}
/** When each trigger of a change would have fired, as Gateway worked it out. */
export interface PreviewTrigger {
  /** Its place in `SetupChange.add`. */
  index: number
  kind: string
  /** The next times a schedule fires, in ms, at most 3. */
  nextRuns: number[]
  /** Recent events that it would have taken. */
  events: { at: number; summary: string }[]
  /** Why it has no `events`. */
  reason?: 'no_recent_events' | 'events_not_kept' | 'unknown'
}
export interface SetupPreview {
  triggers: PreviewTrigger[]
}
export interface Proposal {
  id: string
  /** The run that made it. */
  run: string
  /** `applied`: it set itself up without asking. An accepted or applied one can be undone until `undoUntil`. */
  state: 'open' | 'accepted' | 'replaced' | 'applied' | 'undone' | 'rejected' | 'unknown'
  /** The bot changed since. */
  outdated: boolean
  change: SetupChange
  preview?: SetupPreview
  /** In ms, while it is in force and can still be undone. */
  undoUntil?: number
  /** In ms. */
  createdAt?: number
  settledAt?: number
}
/** A bot that another bot proposes to make, from what the person told it. */
export interface NewBotProposal {
  id: string
  /** The bot whose chat it came from, and its run, when Gateway says. */
  from?: string
  run?: string
  state: 'open' | 'accepted' | 'replaced' | 'rejected' | 'unknown'
  name: string
  job: string
  projects: string[]
  triggers: Trigger[]
  /** In ms. */
  createdAt?: number
  settledAt?: number
  /** The bot that the yes made. */
  bot?: string
}
/** A Slack channel or a Linear team that Nexus's connector sees. */
export interface Named {
  id: string
  name: string
}

type One = { bot: string }
export interface CompanyBot {
  id: string
  name: string
  createdBy: string
  /** Over the last 30 days, and in all. */
  spentUsd: number
  spentTotalUsd: number
  lastRunAt?: string
  /** No run in 30 days, and since when. */
  idle: boolean
  idleSince?: string
}

declare module './api' {
  interface RestApi {
    'bots.list': { params: void; result: Bot[] }
    /** The company's bots with what they spent, for owners and admins. Null: this server has no such view. */
    'bots.org': { params: void; result: CompanyBot[] | null }
    'bots.get': { params: One; result: Bot | null }
    'bots.create': { params: NewBot; result: Bot }
    'bots.change': { params: One & { change: BotChange }; result: Bot }
    'bots.pause': { params: One & { paused: boolean }; result: Bot }
  /** One run by hand, queued. `key`: of this press, so that it starts one run however often it arrives. */
  'bots.run': { params: One & { key: string }; result: void }
    /** One that is gone already counts as deleted. */
    'bots.delete': { params: One; result: void }
    'bots.runs': { params: One & { limit: number; before?: string }; result: RunPage }
    /** The bot's one chat, made when there is none. */
    'bots.openChat': { params: One; result: string }
    'bots.chat': { params: One & { chat: string }; result: BotChat }
    /** It forgets its conversation: the next message begins a new one. The old one stays in the history. */
    'bots.fresh': { params: One & { chat: string }; result: void }
    'bots.send': { params: One & { chat: string; text: string; key: string }; result: Run | null }
    'bots.takeBack': { params: One & { run: string }; result: void }
    'bots.steps': { params: { session: string; after: number }; result: RunSteps }
    'bots.stop': { params: { session: string }; result: void }
    'bots.stopTurn': { params: One & { run: string }; result: void }
    /** Drops the events that wait with this one. */
    'bots.skip': { params: One & { run: string }; result: void }
    'bots.triggers': { params: One; result: Trigger[] }
    'bots.addTrigger': { params: One & { trigger: TriggerRequest; key: string }; result: void }
    /** It replaces the whole trigger. */
    'bots.setTrigger': { params: One & { id: string; trigger: TriggerRequest }; result: void }
    'bots.removeTrigger': { params: One & { id: string }; result: void }
    /** The newest first. */
    'bots.proposals': { params: One; result: Proposal[] }
    /** The person's yes to one. `zone`: theirs, for a schedule that names none. Again on an accepted one changes nothing. */
    'bots.acceptProposal': { params: One & { id: string; zone: string }; result: Proposal[] }
    /** The person's no. */
    'bots.rejectProposal': { params: One & { id: string }; result: Proposal[] }
    /** Takes back an accepted or applied one while its time to undo lasts: the setup is as it was before. */
    'bots.undoProposal': { params: One & { id: string }; result: Proposal[] }
    /** When the triggers of a change would fire, and which recent events they would have taken. */
    'bots.preview': { params: One & { change: SetupChange }; result: SetupPreview }
    /** The new bots that bots proposed, decided ones too. Empty on a Gateway that has none. */
    'bots.newProposals': { params: void; result: NewBotProposal[] }
    /** The person's yes: it makes the bot. */
    'bots.acceptNewBot': { params: { id: string; zone: string }; result: Bot }
    'bots.rejectNewBot': { params: { id: string }; result: void }
    'bots.slackChannels': { params: void; result: Named[] }
    'bots.linearTeams': { params: void; result: Named[] }
  }
}

export default defineLater<'bots'>(
  {
    'bots.list': true,
    'bots.org': true,
    'bots.get': true,
    'bots.create': true,
    'bots.change': true,
    'bots.pause': true,
    'bots.run': true,
    'bots.delete': true,
    'bots.runs': true,
    'bots.openChat': true,
    'bots.chat': true,
    'bots.fresh': true,
    'bots.send': true,
    'bots.takeBack': true,
    'bots.steps': true,
    'bots.stop': true,
    'bots.stopTurn': true,
    'bots.skip': true,
    'bots.triggers': true,
    'bots.addTrigger': true,
    'bots.setTrigger': true,
    'bots.removeTrigger': true,
    'bots.proposals': true,
    'bots.acceptProposal': true,
    'bots.rejectProposal': true,
    'bots.undoProposal': true,
    'bots.preview': true,
    'bots.newProposals': true,
    'bots.acceptNewBot': true,
    'bots.rejectNewBot': true,
    'bots.slackChannels': true,
    'bots.linearTeams': true,
  },
  async () => (await import('./bots/calls')).default,
)
