import { doing } from '@/features/team'
import type { Teammate } from '@shared/rest/team'

// Who is online on Members, as GPUI's members_presence.rs has it. Gateway reports a teammate who hides their status as
// offline, so only your own row can say that it is hidden.

export interface Live {
  status: 'active' | 'idle' | 'offline' | 'hidden'
  text: string
  /** The person runs agents now. */
  running: boolean
}
export type Filter = 'all' | 'online' | 'running'

export function liveOf(member: Teammate | undefined, own: boolean, showOnline: boolean): Live {
  if (own && !showOnline) return { status: 'hidden', text: 'Hidden from teammates', running: false }
  if (!member?.online) return { status: 'offline', text: 'Offline', running: false }
  const label = doing(member)
  if (!label) return { status: 'idle', text: 'Idle', running: false }
  return { status: 'active', text: label.charAt(0).toUpperCase() + label.slice(1), running: member.activity?.kind === 'agents' && !!member.activity.count }
}

export const passes = (filter: Filter, live: Live | undefined) => filter === 'all' || (!!live && (filter === 'running' ? live.running : live.status === 'active' || live.status === 'idle'))
