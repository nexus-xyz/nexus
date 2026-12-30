import type { Brief, Intro, AnswerModel, ApprovalsView, Child, HoldState, Imported, Look, Looks, Mentions, MemoryView, PauseView, PrivacyView, Revoked, TrustLevel, Watch, WatchChange, WatchesView } from '../nexus-agent/settings'
import type { Decided, VaultUse, VaultView } from '../nexus-agent/vault'
import type { Routine, RoutineProposal, RoutineRun, RoutinesView } from '../nexus-agent/routines'
import type { NexusVoice } from '../nexus-agent/personality'
import { defineLater } from './api'

// What a person sets for Nexus, their own agent: what it remembers, what it may do alone, what it watches. The agent
// service answers these, not Gateway, so each needs its address (src/shared/agentApi.ts). `null`: this person's service
// does not offer it, and the page leaves it out.

/** Where Nexus may run. */
export const PLACES = ['cloud', 'this-computer', 'own-machine'] as const
export type Place = (typeof PLACES)[number]
export interface RunsOn {
  place: Place
  allowed: Place[]
  /** The organization no longer allows the place that was chosen. */
  limited: boolean
  /** The organization's limit could not be read. */
  unread: boolean
}
export const AUTO_JOIN = ['off', 'all', 'all_except_one_on_one'] as const
export interface Meetings {
  autoJoin: (typeof AUTO_JOIN)[number]
  externalGuests: 'allowed' | 'internal_only'
  /** The organization keeps Nexus to internal meetings, whatever stands here. */
  stricter: boolean
}

export interface NewNote {
  text: string
  kind?: string
}

declare module './api' {
  interface RestApi {
    'nexus.model': { params: void; result: AnswerModel | null }
    'nexus.setModel': { params: { model: string }; result: AnswerModel | null }

    'nexus.context': { params: void; result: Mentions }

    /** `null`: the service has no choice of a place. */
    'nexus.runsOn': { params: void; result: RunsOn | null }
    'nexus.setRunsOn': { params: { place: Place }; result: RunsOn }
    /** The person's own, at Gateway. `null`: meetings are off. */
    'nexus.meetings': { params: void; result: Meetings | null }
    'nexus.setMeetings': { params: Partial<Pick<Meetings, 'autoJoin' | 'externalGuests'>>; result: void }
    /** Its name and how it sounds, at Gateway. `null`: this Gateway keeps none. */
    'nexus.voice': { params: void; result: NexusVoice | null }
    'nexus.setVoice': { params: NexusVoice; result: void }

    /** `null`: none today, or the service writes none. */
    'nexus.brief': { params: void; result: Brief | null }
    /** The first time only. `null`: they saw it, or the service has none. */
    'nexus.intro': { params: void; result: Intro | null }
    /** Nobody has told the service yet that this person met Nexus, on any device. */
    'nexus.firstOpen': { params: void; result: boolean }
    /** Its service can look for work in what the person connected. */
    'nexus.finds': { params: void; result: boolean }
    /** Whether it looks for work each weekday morning. `null`: its service cannot. */
    'nexus.look': { params: void; result: Looks | null }
    /** What it finds comes into `session`. Nothing runs before the first morning. */
    'nexus.keepLook': { params: { session: string; timezone: string }; result: Look }
    'nexus.stopLook': { params: { id: string }; result: void }
    'nexus.introSeen': { params: void; result: void }

    'nexus.memory': { params: void; result: MemoryView | null }
    'nexus.addNote': { params: { text: string }; result: void }
    'nexus.editNote': { params: { id: string; text: string }; result: void }
    'nexus.forgetNote': { params: { id: string }; result: void }
    'nexus.forgetAll': { params: void; result: void }
    'nexus.learn': { params: { paused: boolean }; result: void }
    /** Whether long conversations are summarized by themselves. Null: the service has no choice about it. */
    'nexus.summarizes': { params: void; result: { on: boolean } | null }
    'nexus.setSummarizes': { params: { on: boolean }; result: void }
    'nexus.setSigns': { params: { on: boolean }; result: void }
    'nexus.importNotes': { params: { from: string; notes: NewNote[] }; result: Imported }
    'nexus.undoImport': { params: { id: string }; result: { forgotten: number } }

    'nexus.approvals': { params: void; result: ApprovalsView | null }
    /** `null`: the organization's own line again. */
    'nexus.setSpendLine': { params: { usd: string | null }; result: void }
    'nexus.setTrust': { params: { userId: string; level: TrustLevel }; result: void }
    /** Without an id: all of them. */
    'nexus.forgetRules': { params: { id?: string }; result: void }

    'nexus.privacy': { params: void; result: PrivacyView | null }
    'nexus.paused': { params: void; result: PauseView | null }
    'nexus.pause': { params: { paused: boolean }; result: PauseView }
    'nexus.revoke': { params: { accounts: boolean }; result: Revoked }

    /** Which logins it may use, what waits, and the card. Never a password. `null`: there is no vault. */
    'nexus.vault': { params: void; result: VaultView | null }
    'nexus.vaultUses': { params: void; result: VaultUse[] | null }
    /** Only ever less than before. `stopped`: how many tasks were using it. */
    'nexus.limitLogin': { params: { id: string; to: 'each' | 'none' }; result: { stopped: number } }
    'nexus.freezeCard': { params: { frozen: boolean }; result: void }
    'nexus.allowLogin': { params: { id: string; until: boolean }; result: Decided }
    'nexus.declineLogin': { params: { id: string }; result: void }

    /** What it does at set times. `null`: the service has none of it. */
    'nexus.routines': { params: void; result: RoutinesView | null }
    'nexus.routine': { params: { id: string }; result: { routine: Routine; runs: RoutineRun[] } | null }
    /** It runs once at once, and then at its times where the person is. */
    'nexus.keepRoutine': { params: { proposal: RoutineProposal; timezone: string }; result: Routine }
    'nexus.deleteRoutine': { params: { id: string }; result: void }

    'nexus.watches': { params: void; result: WatchesView | null }
    'nexus.watch': { params: { id: string }; result: { watch: Watch; history: Watch['lastFired'][] } | null }
    'nexus.keepWatch': { params: { proposal: Record<string, unknown> }; result: void }
    'nexus.changeWatch': { params: { id: string; change: WatchChange }; result: void }
    'nexus.deleteWatch': { params: { id: string }; result: void }

    /** The end of the person's referral link. `null`: it admits nobody now. */
    'nexus.inviteCode': { params: void; result: string | null }
    /** The sessions that Nexus started from this one. Gateway knows them. */
    'nexus.children': { params: { session: string }; result: Child[] }
    /** `back`: Nexus follows it again. */
    'nexus.takeOver': { params: { id: string; back?: boolean }; result: void }

    /** A message that goes out in a moment, and can still be taken back. Gateway holds it. */
    'nexus.hold': { params: { id: string }; result: HoldState }
    'nexus.undoHold': { params: { id: string }; result: HoldState }
  }
}

export default defineLater<'nexus'>(
  {
    'nexus.context': true, 'nexus.firstOpen': true, 'nexus.runsOn': true, 'nexus.setRunsOn': true, 'nexus.meetings': true, 'nexus.setMeetings': true, 'nexus.voice': true, 'nexus.setVoice': true, 'nexus.model': true, 'nexus.setModel': true, 'nexus.brief': true, 'nexus.intro': true, 'nexus.finds': true, 'nexus.look': true, 'nexus.keepLook': true, 'nexus.stopLook': true, 'nexus.introSeen': true, 'nexus.memory': true, 'nexus.addNote': true, 'nexus.editNote': true, 'nexus.forgetNote': true, 'nexus.forgetAll': true, 'nexus.learn': true, 'nexus.importNotes': true, 'nexus.undoImport': true,
    'nexus.approvals': true, 'nexus.summarizes': true, 'nexus.setSummarizes': true, 'nexus.setSigns': true, 'nexus.setSpendLine': true, 'nexus.setTrust': true, 'nexus.forgetRules': true, 'nexus.privacy': true, 'nexus.paused': true, 'nexus.pause': true, 'nexus.revoke': true, 'nexus.vault': true, 'nexus.vaultUses': true, 'nexus.limitLogin': true, 'nexus.freezeCard': true, 'nexus.allowLogin': true, 'nexus.declineLogin': true,
    'nexus.routines': true, 'nexus.routine': true, 'nexus.keepRoutine': true, 'nexus.deleteRoutine': true, 'nexus.watches': true, 'nexus.watch': true, 'nexus.keepWatch': true, 'nexus.changeWatch': true, 'nexus.deleteWatch': true, 'nexus.inviteCode': true, 'nexus.children': true, 'nexus.takeOver': true, 'nexus.hold': true, 'nexus.undoHold': true,
  },
  async () => (await import('../nexus-agent/settings')).handlers,
)
