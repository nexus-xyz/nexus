import { START } from '../data'
import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'

// The app tells ages by the fake core's clock, so these are on it too.
const BORN = Date.now()
const ago = (hours: number) => new Date(START + Date.now() - BORN - hours * 3_600_000).toISOString()
export const one = (id: string, kind: string, group: string, subjectText: string, hours: number, extra: object = {}) => ({ id, kind, group, subjectText, createdAt: ago(hours), updatedAt: ago(hours), readAt: null as string | null, subject: { type: 'organization', id: 'org_acme' }, sources: [] as object[], count: 1, ...extra })
export const make = () => [
  one('ntf_1', 'requests.approval_waiting', 'requests_and_approvals', 'Nexus wants to merge a pull request', 1, { sources: [{ type: 'approval', approvalId: 'apr_1' }] }),
  one('ntf_2', 'usage.hard_stop_reached', 'usage_and_billing', 'A spending limit stopped a call', 3, { sources: [{ type: 'spend' }] }),
  one('ntf_3', 'security.change', 'account_and_security', 'An API key was created', 5, { sources: [{ type: 'security_change', action: 'key.created' }] }),
  one('ntf_4', 'security.change', 'account_and_security', 'A new sign-in was approved', 6, { sources: [{ type: 'security_change', action: 'auth.device_approved' }] }),
  one('ntf_5', 'requests.member_joined', 'requests_and_approvals', 'Kim Park joined Acme', 30, { sources: [{ type: 'member' }], readAt: ago(20) }),
  one('ntf_6', 'requests.artifact_access_answered', 'requests_and_approvals', 'Ana shared “Launch plan” with you', 50, { sources: [{ type: 'artifact_access', artifactId: 'art_1' }], subject: { type: 'artifact', id: 'art_1' } }),
]

function found(world: World, id: string) {
  const one = part(world, 'inbox', make).find((n) => n.id === id)
  if (!one) throw new Refused(404, 'not_found', 'no such notification')
  return one
}

export default {
  'GET /v1/notifications': ({ world, query }) => {
    const unread = query.get('unread') === 'true'
    return { items: part(world, 'inbox', make).filter((n) => !unread || !n.readAt), nextCursor: null }
  },
  'POST /v1/notifications/:id/read': ({ world, params }) => {
    found(world, params.id!).readAt = ago(0)
  },
  'POST /v1/notifications/:id/done': ({ world, params }) => {
    const all = part(world, 'inbox', make)
    all.splice(all.indexOf(found(world, params.id!)), 1)
  },
} satisfies Routes
