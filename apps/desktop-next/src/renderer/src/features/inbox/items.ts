import type { Notification } from '@shared/rest/inbox'

// How an update reads and where it leads. Updates are Gateway's notifications. The person's sessions are cards (./cards.ts).

export type View = 'you' | 'later' | 'updates' | 'done'
export const VIEWS: { id: View; label: string }[] = [
  { id: 'you', label: 'For you' },
  { id: 'later', label: 'Later' },
  { id: 'updates', label: 'Updates' },
  { id: 'done', label: 'Done' },
]
/** The views of earlier versions, in links that were kept. */
const WAS: Record<string, View> = { system: 'updates', unread: 'updates' }
export const viewOf = (text: string | undefined): View => VIEWS.find((v) => v.id === text)?.id ?? WAS[text ?? ''] ?? 'you'

const NEEDS = new Set([
  'usage.hard_stop_reached',
  'billing.payment_failed',
  'integrations.provider_key_rejected',
  'requests.artifact_access_requested',
  'requests.artifact_reported',
  'requests.skill_promotion_requested',
  'requests.connector_requested',
  'requests.approval_waiting',
])

/** A call that a limit stopped is an hour's trouble: after two days it is history. */
const STOPPED = 2 * 24 * 60 * 60 * 1000
/** Whether it waits for this person, so that it is a card and not one of the updates. */
export const needsPerson = ({ kind, at }: Notification, now: number) => NEEDS.has(kind) && (kind !== 'usage.hard_stop_reached' || now - Date.parse(at) < STOPPED)

const SECURITY: Record<string, string> = {
  'key.created': 'An API key was created',
  'key.revoked': 'An API key was revoked',
  'provider_key.added': 'A provider key was added',
  'provider_key.removed': 'A provider key was removed',
  'provider_key.disabled': 'A provider key was disabled',
  'provider_key.enabled': 'A provider key was enabled',
  'member.role_changed': "A member's role changed",
  'member.removed': 'A member was removed',
  'org.owner_transferred': 'Organization ownership changed',
  'auth.device_approved': 'A new sign-in was approved',
  'cloud_history.break_glass_read': "Nexus read a cloud session's history",
}

const GROUPS: Record<string, string> = {
  my_sessions: 'My sessions',
  usage_and_billing: 'Usage and billing',
  requests_and_approvals: 'Requests and approvals',
  automations_and_integrations: 'Automations and integrations',
  account_and_security: 'Account and security',
}

export type Kind = 'approval' | 'security' | 'billing' | 'request' | 'integration' | 'activity'
/** A settings section of this app, an artifact of the Library, a meeting, or an address outside of the app. */
export type Target = { settings: string; row?: string } | { artifact: string } | { meeting: string } | { site: string }

export interface Entry {
  id: string
  kind: Kind
  title: string
  context: string
  read: boolean
  count: number
  at: string
  target?: Target
  /** The service that it is about, for its logo. */
  service?: string
}

function securityTarget(action: string): Target {
  if (action.startsWith('provider_key.')) return { settings: 'providers' }
  if (action.startsWith('key.')) return { settings: 'api-keys' }
  if (action === 'org.recovery_key_changed') return { settings: 'general' }
  if (action.startsWith('member.') || action.startsWith('org.')) return { settings: 'members' }
  return { settings: 'audit' }
}

export function targetOf(item: Notification): Target | undefined {
  const source = item.sources[0]
  const type = source?.type ?? ''
  const { kind } = item
  if (type === 'artifact_access_answer' || kind === 'requests.artifact_access_answered') return source?.outcome === 'granted' && source.artifactId ? { site: `/a/${encodeURIComponent(source.artifactId)}` } : undefined
  if (type === 'artifact_report' || kind === 'requests.artifact_reported') return { settings: 'external-shares', row: source?.artifactId || item.subject.id || undefined }
  if (type === 'artifact_access' && source?.artifactId) return { artifact: source.artifactId }
  if (kind.startsWith('requests.skill_promotion')) {
    const only = item.sources.find((s) => s.promotionId)?.promotionId
    // features/skills reads the row: one request, or those that the person sent.
    return { settings: 'skill-requests', row: only && item.count <= 1 ? `request:${only}` : kind.endsWith('requested') ? undefined : 'mine' }
  }
  if (item.subject.type === 'artifact' && item.subject.id) return { artifact: item.subject.id }
  if (type === 'app_hosting' && source?.appId) return { settings: 'apps', row: source.appId }
  if (type === 'meeting' && source?.meetingId) return { meeting: source.meetingId }
  if (type === 'limit_change') return { settings: 'usage-limits' }
  if (type === 'spend' || type === 'usage_month' || kind === 'usage.hard_stop_reached' || kind === 'usage.month_report') return { settings: 'usage' }
  // A reviewer sees the requests, the person who asked sees their connectors.
  if (kind === 'requests.connector_requested') return { settings: 'connector-rules', row: 'requests' }
  if (type === 'connector_request' || kind === 'requests.connector_request_decided') return { settings: 'connections' }
  if (['billing_change', 'billing_period', 'billing_state', 'owner_ask'].includes(type) || kind === 'billing.payment_failed') return { settings: 'billing' }
  if (type === 'member' || kind === 'requests.member_joined') return { settings: 'members' }
  if (type === 'security_change') return securityTarget(source?.action ?? '')
  if (type === 'provider_key' || kind === 'integrations.provider_key_rejected') return { settings: 'providers' }
  if (type === 'github_installation' || kind === 'integrations.connector_disconnected') return { settings: 'repositories' }
  if (type === 'referral') return { settings: 'referrals' }
  if (type === 'approval' && source?.approvalId) return { site: `/app/approvals/${encodeURIComponent(source.approvalId)}` }
  return undefined
}

export function entryOf(item: Notification): Entry {
  const source = item.sources[0]
  const joined = item.kind === 'requests.member_joined'
  const kind: Kind =
    source?.type === 'security_change'
      ? 'security'
      : source?.type === 'approval'
        ? 'approval'
        : item.group === 'usage_and_billing'
          ? 'billing'
          : item.group === 'requests_and_approvals' && !joined
            ? 'request'
            : item.group === 'automations_and_integrations'
              ? 'integration'
              : 'activity'
  return {
    id: item.id,
    kind,
    title: (kind === 'security' && SECURITY[source?.action ?? '']) || item.text,
    context: GROUPS[item.group] ?? 'Notifications',
    read: item.read,
    count: item.count,
    at: item.at,
    target: targetOf(item),
    service: source?.type === 'github_installation' ? 'github' : undefined,
  }
}

/** Rows shown as one: a day's account changes, or the same thing again and again. Each keeps its own target and marks. */
export interface Group {
  key: string
  title: string
  items: Entry[]
}

export function countedTitle(title: string, items: readonly { count: number }[]) {
  const count = items.reduce((n, entry) => n + entry.count, 0)
  if (count <= 1) return title
  return title.endsWith(' a call') ? `${title.slice(0, -' a call'.length)} ${count} calls` : `${title} ×${count}`
}

export function groupsOf(entries: readonly Entry[]): Group[] {
  const groups: Group[] = []
  const days = new Map<string, Group>()
  for (let i = 0; i < entries.length; i++) {
    const head = entries[i]!
    const day = head.kind === 'security' ? head.at.slice(0, 10) : ''
    const held = day ? days.get(day) : undefined
    if (held) {
      held.items.push(head)
      held.title = `${held.items.reduce((n, e) => n + e.count, 0)} account changes`
      continue
    }
    const group = { key: day ? `account:${day}` : head.id, title: head.title, items: [head] }
    if (day) days.set(day, group)
    if (head.kind !== 'security') {
      for (let next = entries[i + 1]; next && next.title === head.title && next.context === head.context && next.kind === head.kind; next = entries[i + 1]) {
        group.items.push(next)
        i++
      }
      if (group.items.length > 1) group.title = countedTitle(head.title, group.items)
    }
    groups.push(group)
  }
  return groups
}

/** The updates, the newest first: all that is no card. */
export const entriesOf = (items: readonly Notification[], now: number): Entry[] =>
  [...new Map(items.map((item) => [item.id, item])).values()]
    .filter((item) => !needsPerson(item, now))
    .map(entryOf)
    .sort((a, b) => b.at.localeCompare(a.at))
