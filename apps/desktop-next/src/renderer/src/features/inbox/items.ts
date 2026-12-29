import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Notification } from '@shared/rest/inbox'
import { movedAt, statusOf } from '@shared/view-models/attention'
import { millis } from '@shared/view-models/time'

// How a row reads and where it leads, as GPUI does it (crates/nexus-desktop-inbox/src/rules.rs and
// crates/nexus-workbench/src/session_notices.rs). Rows are Gateway's notifications and the person's Code sessions.

export type View = 'all' | 'needs' | 'agents' | 'system' | 'unread'
export const VIEWS: { id: View; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'needs', label: 'Requests' },
  { id: 'agents', label: 'Agents' },
  { id: 'system', label: 'System' },
  { id: 'unread', label: 'Unread' },
]
export const viewOf = (text: string | undefined): View => (VIEWS.some((v) => v.id === text) ? (text as View) : 'all')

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

export type Kind = 'approval' | 'error' | 'security' | 'billing' | 'request' | 'integration' | 'activity' | 'finished'
/** A settings section of this app, an artifact of the Library, or a path of the web app. */
export type Target = { settings: string; row?: string } | { artifact: string } | { web: string } | { site: string } | { session: string }

export interface Entry {
  id: string
  kind: Kind
  title: string
  context: string
  needsYou: boolean
  read: boolean
  count: number
  at: string
  target?: Target
  /** The service that it is about, for its logo. */
  service?: string
  /** Gateway's. False: one of the person's sessions, marked on this device. */
  remote: boolean
  /** The approval it waits for, when it is one. */
  approval?: string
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
  if (type === 'artifact_report' || kind === 'requests.artifact_reported') return { web: '/artifacts/external' }
  if (type === 'artifact_access' && source?.artifactId) return { artifact: source.artifactId }
  if (kind.startsWith('requests.skill_promotion')) {
    const only = item.sources.find((s) => s.promotionId)?.promotionId
    // features/skills reads the row: one request, or those that the person sent.
    return { settings: 'skill-requests', row: only && item.count <= 1 ? `request:${only}` : kind.endsWith('requested') ? undefined : 'mine' }
  }
  if (item.subject.type === 'artifact' && item.subject.id) return { artifact: item.subject.id }
  if (type === 'app_hosting' && source?.appId) return { web: `/apps?app=${encodeURIComponent(source.appId)}` }
  if (type === 'meeting' && source?.meetingId) return { web: `/meetings/${encodeURIComponent(source.meetingId)}` }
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
    needsYou: NEEDS.has(item.kind),
    read: item.read,
    count: item.count,
    at: item.at,
    target: targetOf(item),
    service: source?.type === 'github_installation' ? 'github' : undefined,
    remote: true,
    ...(kind === 'approval' && source?.approvalId && { approval: source.approvalId }),
  }
}

/** Read and Done of the session rows. Gateway keeps its own for notifications. */
export interface Marks {
  /** When this device first looked: what finished before that is read. */
  baseline: number
  items: Record<string, { readAt: number; doneAt?: number }>
}

const KEPT = 500

export function markedRows(marks: Marks, ids: readonly string[], what: 'read' | 'done', now: number): Marks {
  const items = { ...marks.items }
  for (const id of ids) items[id] = { readAt: now, doneAt: what === 'done' ? now : items[id]?.doneAt }
  const newest = Object.entries(items).sort(([, a], [, b]) => Math.max(b.readAt, b.doneAt ?? 0) - Math.max(a.readAt, a.doneAt ?? 0))
  return { baseline: marks.baseline, items: Object.fromEntries(newest.slice(0, KEPT)) }
}

const RECENT = 7 * 24 * 60 * 60 * 1000
const RECENT_ROWS = 50

/** The sessions that failed or finished this week. One that waits for an answer is under Needs you in Work, not here. */
export function sessionEntries(rows: readonly SessionRow[], projects: ReadonlyMap<string, string>, marks: Marks, now: number): Entry[] {
  const all = rows.flatMap((row): Entry[] => {
    if (row.kind === 'chat' || row.archived) return []
    const status = statusOf(row)
    const at = movedAt(row)
    const failed = status === 'error'
    if (!failed && !(status === 'idle' && at > millis(row.createdAt) && now - at <= RECENT)) return []
    // Each turn makes a new notice, so the time is part of the id.
    const id = `code:${row.where.kind}:${row.id}:${failed ? 'error' : 'finished'}:${at}`
    const mark = marks.items[id]
    if (mark?.doneAt !== undefined) return []
    const title = row.title || 'Untitled session'
    const place = `${projects.get(row.project ?? '') ?? 'No project'} · ${row.where.kind === 'server' ? 'A server' : row.where.kind === 'cloud' ? 'Cloud' : (row.where.name ?? 'This computer')}`
    return [
      {
        id,
        kind: failed ? 'error' : 'finished',
        title: failed ? title : `${row.title || 'Your session'} is ready to review`,
        context: failed ? `Stopped with an error · ${place}` : place,
        needsYou: false,
        read: mark !== undefined || (!failed && at <= marks.baseline),
        count: 1,
        at: new Date(at).toISOString(),
        target: { session: row.id },
        remote: false,
      },
    ]
  })
  let finished = 0
  return all.sort((a, b) => b.at.localeCompare(a.at)).filter((e) => e.kind !== 'finished' || ++finished <= RECENT_ROWS)
}

/** Which buttons a row offers. */
export const actionsOf = (entry: Entry) => ({ read: !entry.read, done: true })

/** Rows shown as one: a day's account changes, or the same thing again and again. Each keeps its own target and marks. */
export interface Group {
  key: string
  title: string
  items: Entry[]
}

export function groupsOf(entries: readonly Entry[]): Group[] {
  const groups: Group[] = []
  const days = new Map<string, Group>()
  for (let i = 0; i < entries.length; i++) {
    const head = entries[i]!
    const day = head.kind === 'security' && !head.needsYou ? head.at.slice(0, 10) : ''
    const held = day ? days.get(day) : undefined
    if (held) {
      held.items.push(head)
      held.title = `${held.items.reduce((n, e) => n + e.count, 0)} account changes`
      continue
    }
    const group = { key: day ? `account:${day}` : head.id, title: head.title, items: [head] }
    if (day) days.set(day, group)
    if (head.kind !== 'security') {
      for (let next = entries[i + 1]; next && next.needsYou === head.needsYou && next.remote === head.remote && next.title === head.title && next.context === head.context && next.kind === head.kind; next = entries[i + 1]) {
        group.items.push(next)
        i++
      }
      if (group.items.length > 1) {
        const count = group.items.reduce((n, e) => n + e.count, 0)
        group.title = head.title.endsWith(' a call') ? `${head.title.slice(0, -' a call'.length)} ${count} calls` : `${head.title} ×${count}`
      }
    }
    groups.push(group)
  }
  return groups
}

const AGENTS: ReadonlySet<Kind> = new Set(['approval', 'error', 'finished'])
/** Which rows a view has, as on the website. A bill that needs the person is under Requests and under System. */
const HAS: Record<View, (entry: Entry) => boolean> = {
  all: () => true,
  needs: ({ needsYou, kind }) => needsYou || kind === 'request',
  agents: ({ kind }) => AGENTS.has(kind),
  system: ({ kind }) => kind !== 'request' && !AGENTS.has(kind),
  unread: ({ read }) => !read,
}

/** The rows of a view: what needs the person first, then newest first. */
export function entriesOf(items: readonly Notification[], view: View, sessions: readonly Entry[] = []): Entry[] {
  return [...new Map(items.map((i) => [i.id, entryOf(i)])).values(), ...sessions]
    .filter(HAS[view])
    .sort((a, b) => Number(b.needsYou) - Number(a.needsYou) || b.at.localeCompare(a.at))
}

const EMPTY: Record<View, { title: string; description: string }> = {
  all: { title: "You're all caught up", description: 'Sessions that finish or fail, and updates from your organization, show here.' },
  needs: { title: 'No requests', description: 'Requests from your organization show here. Approvals and questions from your sessions are under Needs input in Work.' },
  agents: { title: 'Nothing from your agents', description: 'Sessions that finish or fail show here.' },
  system: { title: 'No updates', description: 'Billing, security, connections and members show here.' },
  unread: { title: 'No unread items', description: "You've read everything in your Inbox." },
}
export const emptyOf = (view: View) => EMPTY[view]
