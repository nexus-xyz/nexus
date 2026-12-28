import type { Teammate } from '@shared/rest/team'

// The team's words and order, as nexus-desktop-core's presence.rs has them.

export const SHOWN = 8

export const nameOf = ({ name, email }: Teammate) => name?.trim() || email?.split('@')[0] || 'Someone'

/** The signed-in person's own row apart from teammates, so that counts leave them out. Online ones come first. */
export function split(members: readonly Teammate[], email: string | null | undefined) {
  const own = members.find((member) => !!email && member.email?.toLowerCase() === email.toLowerCase())
  return { own, others: members.filter((member) => member !== own).sort((a, b) => Number(b.online) - Number(a.online)) }
}

export function ownStatus(online: boolean, visible: boolean) {
  if (!visible) return 'Hidden from teammates'
  return online ? 'Online · visible to teammates' : 'Offline · visible to teammates'
}

export function doing({ online, activity }: Teammate): string | undefined {
  if (!online || !activity) return undefined
  if (activity.kind === 'chatting') return 'in a session'
  if (activity.kind === 'agents' && activity.count) return `running ${activity.count > 9 ? '9+' : activity.count} ${activity.count === 1 ? 'agent' : 'agents'}`
  if (activity.kind === 'page') {
    const title = activity.title?.split(/\s+/).join(' ').trim()
    return title ? `editing ${title.length > 40 ? `${title.slice(0, 39).trimEnd()}…` : title}` : 'editing a page'
  }
  return undefined
}
