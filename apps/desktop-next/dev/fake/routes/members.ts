import { faces } from '../faces'
import { Bytes, part, Refused, type Routes } from '../routes'
import type { World } from '../world'

const people = () => [
  { userId: 'u_sam', name: 'Sam Example', email: 'sam@example.com', role: 'owner', spentUsd: 214.5 },
  { userId: 'u_ana', name: 'Ana Lima', email: 'ana@example.com', role: 'admin', spentUsd: 88.1 },
  { userId: 'u_kim', name: 'Kim Park', email: 'kim@example.com', role: 'member', spentUsd: 0.004 },
]
const domains = () => [{ id: 'dom_1', domain: 'example.com', enrollmentMode: 'automatic_invitation', verified: true, pendingInvitations: 2 }, { id: 'dom_2', domain: 'sso.example.com', enrollmentMode: 'enterprise_sso', verified: true, pendingInvitations: 0 }]

// Presence is in board.ts, with the rest of the team.

const ME = 'u_sam'
/** The domains the signed-in person has a verified email on. */
const MY_DOMAINS = ['example.com', 'acme.test']
const bad = (message: string) => new Refused(400, 'invalid_request_error', message)
function member(world: World, id: string) {
  const one = part(world, 'members', people).find((person) => person.userId === id)
  if (!one) throw new Refused(404, 'not_found', 'no such member')
  return one
}

interface Invite {
  id: string
  email: string
  role: string
  createdAt: string
  expiresAt: string
  sentAt: string
  expired: boolean
}
const invited = (id: string, email: string, role: string, day: string, expired = false): Invite => ({ id, email, role, createdAt: day, expiresAt: day, sentAt: day, expired })
const invites = (): Invite[] => [invited('inv_1', 'jo@example.com', 'member', '2026-12-21T09:00:00Z'), invited('inv_2', 'ravi@example.com', 'admin', '2026-12-02T09:00:00Z', true)]
function invitation(world: World, id: string) {
  const one = part(world, 'invitations', invites).find((each) => each.id === id)
  if (!one) throw new Refused(404, 'not_found', 'no such invitation')
  return one
}

/** Three people and four seats: one invitation fits, a second one needs a seat. */
const seats = () => ({ limit: 4, pending: 0 })

export default {
  'GET /v1/billing/managers': ({ world }) => ({ managers: part(world, 'billingManagers', () => [] as { userId: string }[]) }),
  'PUT /v1/billing/managers/:id': ({ world, params }) => { part(world, 'billingManagers', () => [] as { userId: string }[]).push({ userId: params.id! }); return {} },
  'DELETE /v1/billing/managers/:id': ({ world, params }) => { const rows = part(world, 'billingManagers', () => [] as { userId: string }[]); const i = rows.findIndex((one) => one.userId === params.id); if (i >= 0) rows.splice(i, 1); return {} },
  'GET /v1/orgs/members': ({ world }) => ({ members: part(world, 'members', people).map((one) => ({ ...one, photo: faces(world).of[one.userId] })) }),
  'GET /v1/orgs/photos/:hash': ({ world, params }) => {
    const file = faces(world).files[params.hash!]
    if (!file) throw new Refused(404, 'photo_not_found', 'no such photo')
    return new Bytes(file, 'image/jpeg')
  },
  'POST /v1/orgs/invitations': ({ world, body }) => {
    const input = body as { emails?: unknown; role?: unknown; dryRun?: unknown; expect?: unknown; addSeats?: unknown }
    if (input.dryRun !== undefined && typeof input.dryRun !== 'boolean') throw bad('dryRun must be true or false')
    if (input.role !== undefined && input.role !== 'member' && input.role !== 'admin') throw bad('role must be member or admin')
    if (input.expect !== undefined && !Number.isInteger(input.expect)) throw bad('expect must be a whole number: the count of invitations you confirmed')
    if (!Array.isArray(input.emails) || !input.emails.length) throw bad('give emails (a list) or pending: true')
    const wrong = input.emails.find((email) => typeof email !== 'string' || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email.trim()))
    if (wrong !== undefined) throw bad(`not a valid email: ${String(wrong)}`)
    const emails = [...new Set((input.emails as string[]).map((email) => email.trim().toLowerCase()))]
    const { dryRun, expect, addSeats } = input as { dryRun?: boolean; expect?: number; addSeats?: boolean }
    const members = part(world, 'members', people)
    const org = part(world, 'inviteSeats', seats)
    const waiting = part(world, 'invitations', invites)
    const has = (email: string) => (members.some((one) => one.email === email) ? 'already_member' : waiting.some((one) => one.email === email && !one.expired) ? 'already_invited' : '')
    const fresh = emails.filter((email) => !has(email))
    const free = Math.max(0, org.limit - members.length - org.pending)
    const needed = Math.max(0, fresh.length - free)
    // An address at `bounces.example` is one that the mail does not reach.
    const results = emails.map((email) => (!fresh.includes(email) ? { email, status: has(email) } : dryRun ? { email, status: 'would_invite' } : email.endsWith('@bounces.example') ? { email, status: 'failed', message: 'The email could not be sent.' } : { email, status: 'sent' }))
    const need = { limit: org.limit, free, pending: org.pending, available: free, needed, canBuy: true, perSeatUsd: '20', amountDueUsd: (needed * 12.4).toFixed(2), interval: 'month' }
    if (dryRun) return { toSend: fresh.length, results, seats: need }
    if (fresh.length > 1 && expect === undefined) throw bad(`this sends ${fresh.length} invitation emails; confirm with expect: ${fresh.length}`)
    if (expect !== undefined && expect !== fresh.length) throw new Refused(409, 'invite_count_changed', 'The list changed since it was checked. Send again.')
    if (needed > 0 && !addSeats) throw new Refused(409, 'no_free_seat', 'No seat is free.', need)
    org.limit += needed
    org.pending += fresh.length
    for (const one of results) if (one.status === 'sent') waiting.push(invited(`inv_${waiting.length + 3}`, one.email, (input.role as string) ?? 'member', new Date().toISOString()))
    return { results, seatsAdded: needed }
  },
  'GET /v1/orgs/invitations': ({ world }) => {
    if (world.rest?.clerkHoldsOrgs) throw new Refused(409, 'use_nexus_ui', "Clerk holds this Gateway's invitations; use Nexus UI → Members")
    return { invitations: part(world, 'invitations', invites) }
  },
  'POST /v1/orgs/invitations/:id/resend': ({ world, params }) => {
    const one = invitation(world, params.id!)
    Object.assign(one, { sentAt: new Date().toISOString(), expired: false })
    return { email: one.email, status: 'sent', invitationId: one.id }
  },
  'DELETE /v1/orgs/invitations/:id': ({ world, params }) => {
    const all = part(world, 'invitations', invites)
    all.splice(all.indexOf(invitation(world, params.id!)), 1)
    return { revoked: true }
  },
  'POST /v1/orgs/members/:id/role': ({ world, params, body }) => {
    const { role } = body as { role?: unknown }
    if (role !== 'admin' && role !== 'member') throw bad('role must be admin or member')
    const one = member(world, params.id!)
    if (one.role === 'owner') throw new Refused(409, 'owner_role', "the owner's role changes only by transferring ownership")
    one.role = role
    return { userId: one.userId, role }
  },
  'DELETE /v1/orgs/members/:id': ({ world, params }) => {
    if (member(world, params.id!).role === 'owner') throw new Refused(409, 'owner_role', 'the owner cannot be removed; transfer ownership first')
    if (params.id === ME) throw new Refused(409, 'self_removal', 'you cannot remove yourself; ask another owner or admin')
    const all = part(world, 'members', people)
    all.splice(all.findIndex((one) => one.userId === params.id), 1)
  },
  'POST /v1/orgs/owner': ({ world, body }) => {
    const { userId } = body as { userId?: unknown }
    if (typeof userId !== 'string') throw bad('userId is required')
    if (member(world, ME).role !== 'owner') throw new Refused(403, 'role_required', 'only the owner can transfer ownership')
    if (userId === ME) throw bad('you already own this org')
    member(world, userId).role = 'owner'
    member(world, ME).role = 'admin'
  },
  'GET /v1/orgs/domains': ({ world }) => ({ domains: part(world, 'domains', domains) }),
  'POST /v1/orgs/domains': ({ world, body }) => {
    const { domain, enrollmentMode = 'automatic_invitation' } = body as { domain?: unknown; enrollmentMode?: string }
    if (typeof domain !== 'string') throw bad('domain is required, as acme.com')
    const name = domain.trim().replace(/\.+$/, '').toLowerCase()
    if (!['automatic_invitation', 'automatic_suggestion', 'manual_invitation'].includes(enrollmentMode)) throw bad('enrollmentMode must be one of automatic_invitation, automatic_suggestion, manual_invitation')
    if (!/^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/.test(name)) throw new Refused(400, 'invalid_domain', `not a domain: ${domain}`)
    if (name === 'gmail.com' || name === 'outlook.com') throw new Refused(400, 'public_mail_domain', `${name} is a public mail provider: anyone can have an email there, so it cannot admit people to an organization`)
    if (!MY_DOMAINS.includes(name)) throw new Refused(403, 'domain_not_yours', `add a domain you hold: none of your verified emails is on ${name}; verify one in your profile first`)
    part(world, 'domains', domains).push({ id: `dom_${Date.now()}`, domain: name, enrollmentMode, verified: true, pendingInvitations: 0 })
  },
  'DELETE /v1/orgs/domains/:id': ({ world, params }) => {
    const all = part(world, 'domains', domains)
    all.splice(all.findIndex((one) => one.id === params.id), 1)
  },
} satisfies Routes
