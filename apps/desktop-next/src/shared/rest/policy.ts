import { defineLater } from './api'

export type Agent = 'chat' | 'claude' | 'codex'
/** The organization's rule for one agent, or a team's own rule. */
export type Target = { agent: Agent } | { team: string }
export interface PolicyView {
  /** As Gateway sent it, so that a save keeps what the page does not edit. */
  rule: Record<string, unknown>
  allow: string[]
  deny: string[]
  defaults: Record<string, string>
  custom: boolean
  migrated: boolean
  /** The supported models allowed here, after every level. */
  allowed: string[]
  /** What nexus/auto runs for each agent. */
  effective: Record<string, string>
  notes: string[]
}
export interface Verdict {
  allowed: boolean
  model: string
  reason: string
  /** Which rule decided, in words. */
  rule: string
  warnings: string[]
}
/** What personal bots may do, for the organization or one team. */
export interface BotRules {
  enabled: boolean
  trustCap: 'never' | 'ask_first' | 'replies' | 'trusted'
  crossOwnerMessaging: boolean
}
export interface MeetingRules {
  enabled: boolean
  externalGuests: 'allowed' | 'internal_only'
  askBeforeExternals: boolean
}
export type ControlKind = 'pause' | 'limit' | 'override'
export type ControlLevel = 'organization' | 'team' | 'person' | 'key'
export interface Control {
  id: string
  kind: string
  level: string
  subject: string
  models: string[]
  reason: string
  createdBy: string
  expiresAt: string
}
export interface NewControl {
  kind: ControlKind
  level: ControlLevel
  subject?: string
  models?: string[]
  reason: string
  expiresAt: string
}
export interface Model {
  id: string
  name: string
  provider: string
  description: string
  context: number
  /** 0: not known. */
  maxOutput: number
  inputUsd: string
  outputUsd: string
  allowed: boolean
  comingSoon: boolean
  /** Served, but not something a session runs on: transcription, decisions and the like. */
  service: boolean
  /** The APIs it serves, which say what agents can run it. */
  surfaces: string[]
  /** Whether it can run a session's web search. */
  searches: boolean
  /** Whether a host of it keeps no requests for this organization: only these run an incognito chat. */
  zdr: boolean
}

declare module './api' {
  interface RestApi {
    'policy.view': { params: Target; result: PolicyView }
    'policy.save': { params: Target & { rule: Record<string, unknown> }; result: PolicyView }
    'policy.test': { params: { model: string; as?: string; agent?: Agent; team?: string }; result: Verdict }
    /** A team's controls are on its own route, for those who manage it. */
    'policy.controls': { params: { team?: string }; result: Control[] }
    'policy.addControl': { params: { team?: string; control: NewControl }; result: void }
    'policy.endControl': { params: { team?: string; id: string }; result: void }
    'policy.models': { params: void; result: Model[] }
    /** Null: this server has no such rules, or has the feature off. */
    'policy.bots': { params: { team?: string }; result: BotRules | null }
    'policy.setBots': { params: { team?: string; change: Partial<BotRules> }; result: void }
    'policy.meetings': { params: { team?: string }; result: MeetingRules | null }
    'policy.setMeetings': { params: { team?: string; change: Partial<MeetingRules> }; result: void }
  }
}

export default defineLater<'policy'>(
  { 'policy.view': true, 'policy.save': true, 'policy.test': true, 'policy.controls': true, 'policy.addControl': true, 'policy.endControl': true, 'policy.models': true, 'policy.bots': true, 'policy.setBots': true, 'policy.meetings': true, 'policy.setMeetings': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./policy/calls')).default,
)
