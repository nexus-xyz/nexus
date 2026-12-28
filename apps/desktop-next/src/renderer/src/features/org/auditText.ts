// The audit log's words (crates/nexus-desktop-pages/src/audit.rs).

import type { AuditEvent } from '@shared/rest/audit'

export const RANGES = [
  { value: '24h', label: 'Last 24 hours' },
  { value: '7d', label: 'Last 7 days' },
  { value: '30d', label: 'Last 30 days' },
  { value: '90d', label: 'Last 90 days' },
  { value: 'all', label: 'All time' },
]
export const AREAS = [
  { value: 'all', label: 'Every change' },
  { value: 'team.*', label: 'Teams' },
  { value: 'member.*,invitation.*', label: 'Members and invitations' },
  { value: 'key.*,auth.*,provider_key.*,agent.*', label: 'Keys and sign-ins' },
  { value: 'org.*', label: 'Organization and budget' },
  { value: 'policy.*', label: 'Model policy' },
  { value: 'github.*', label: 'Repositories' },
]
/** Offered when this Gateway writes those events: else the filter finds nothing. */
export const SESSIONS_AREA = { value: 'agent_session.*', label: 'Coding agent sessions' }
export const SCOPES: Record<string, string> = { all: 'Every change in your organization.', team: 'Your changes and those to the teams you lead.' }
const SURFACES: Record<string, string> = { api: 'API', cli: 'CLI', mcp: 'MCP', ui: 'Nexus app', chat: 'Chat', webhook: 'Webhook', system: 'Nexus' }
const KINDS: Record<string, string> = { person: 'signed in', api_key: 'API key', cli: 'CLI sign-in', ui: 'Nexus UI session', ui_session: 'Nexus UI session', module: 'module key', service: 'service account', sandbox: 'sandbox session', operator: 'Nexus operator', agent: 'agent link', platform: 'Nexus service', system: 'system' }
const WORDS: Record<string, string> = { org: 'organization', api_key: 'API key', provider_key: 'provider key', github: 'GitHub', sso: 'SSO', mcp: 'MCP' }
/** `member.role_changed` as a person reads it: "Member role changed". */
export function eventText(action: string): string {
  const said = action
    .split('.')
    .map((part) => WORDS[part] ?? part.replaceAll('_', ' '))
    .join(' ')
  return said.charAt(0).toUpperCase() + said.slice(1)
}
export const surfaceText = (surface: string) => SURFACES[surface] ?? surface
export const kindText = (kind: string) => KINDS[kind] ?? kind

const record = (value: unknown): Record<string, unknown> | null => (value === null || value === undefined ? null : typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : { value })
const text = (value: unknown) => (typeof value === 'string' ? value : '')

export function targetName(e: AuditEvent): string {
  const field = (key: string) => text(record(e.after)?.[key]) || text(record(e.before)?.[key])
  const named = e.targetSlug || e.targetId
  if (e.targetType === 'member') return field('email') || text(e.metadata?.email) || e.targetId
  if (e.targetType === 'org' && !e.targetSlug) return 'This organization'
  // A session has no name in the log, and its id says nothing to a person.
  if (e.action.startsWith('agent_session.')) return ''
  if (e.targetType === 'team' && field('email')) return `${named} · ${field('email')}`
  return named
}

const show = (value: unknown) => (value === null ? 'none' : typeof value === 'string' ? value : JSON.stringify(value))

/** The fields that differ. Null: the side didn't have it. */
export function changes(e: AuditEvent): { field: string; before: string | null; after: string | null }[] {
  const [before, after] = [record(e.before), record(e.after)]
  const fields = [...new Set([...Object.keys(before ?? {}), ...Object.keys(after ?? {})])]
  return fields.flatMap((field) => {
    const has = (side: Record<string, unknown> | null) => !!side && field in side
    if (before && after && has(before) === has(after) && show(before[field]) === show(after[field])) return []
    return [{ field, before: has(before) ? show(before![field]) : null, after: has(after) ? show(after![field]) : null }]
  })
}
