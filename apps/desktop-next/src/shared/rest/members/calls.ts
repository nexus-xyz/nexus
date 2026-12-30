import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { bool, list, num, obj, seg, str } from '../read'

export default defineRest<'members'>({
  'members.list': async (_p, rest) =>
    list(await rest.get('/v1/orgs/members'), 'members', 'data').flatMap((one) =>
      str(one.userId) ? [{ userId: str(one.userId), name: str(one.name), email: str(one.email), role: str(one.role) || 'member', spentUsd: num(one.spentUsd) ?? null, photo: str(one.photo) || null }] : [],
    ),
  'members.photo': async ({ photo }, rest) => {
    try {
      const file = await rest.file(`/v1/orgs/photos/${seg(photo)}`, 20_000)
      const type = /^image\/(png|jpeg|webp)/.exec(file.headers.get('content-type') ?? '')?.[0]
      return type ? `data:${type};base64,${file.data}` : null
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'members.invite': async (body, rest) => {
    const nothing = { results: [], toSend: null, seats: null, seatsAdded: 0 }
    try {
      const answer = obj(await rest.post('/v1/orgs/invitations', body))
      const seats = obj(answer.seats)
      return {
        results: list(answer.results).map((one) => ({ email: str(one.email), status: str(one.status), message: str(one.message) })),
        toSend: num(answer.toSend) ?? null,
        seats: answer.seats ? { needed: num(seats.needed) ?? 0, canBuy: bool(seats.canBuy), perSeatUsd: String(seats.perSeatUsd ?? ''), amountDueUsd: String(seats.amountDueUsd ?? ''), interval: str(seats.interval) } : null,
        seatsAdded: num(answer.seatsAdded) ?? 0,
      }
    } catch (error) {
      const code = error instanceof GatewayError ? error.code : null
      if (code === 'no_free_seat' || code === 'seats_need_billing' || code === 'payment_failed') return { ...nothing, refused: code }
      // Gateway was not reached, or broke on the way: nobody knows what went out.
      if (!body.dryRun && error instanceof GatewayError && (error.status === 0 || error.status >= 500)) return { ...nothing, unsure: error.message }
      throw error
    }
  },
  'members.invitations': async (_p, rest) => {
    try {
      const answer = await rest.get('/v1/orgs/invitations')
      return {
        elsewhere: false,
        list: list(answer, 'invitations').flatMap((one) => (str(one.id) ? [{ id: str(one.id), email: str(one.email), role: str(one.role) || 'member', sentAt: str(one.sentAt) || str(one.createdAt), expired: bool(one.expired) }] : [])),
      }
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'use_nexus_ui') return { elsewhere: true, list: [] }
      throw error
    }
  },
  'members.resendInvitation': async ({ id }, rest) => {
    try {
      const answer = obj(await rest.post(`/v1/orgs/invitations/${seg(id)}/resend`, {}))
      return { status: str(answer.status), message: str(answer.message) }
    } catch (error) {
      // Gateway takes one in ten minutes for each invitation.
      if (error instanceof GatewayError && error.code === 'resend_too_soon') throw new Error('This invitation was sent a few minutes ago. Try again in 10 minutes.', { cause: error })
      throw error
    }
  },
  'members.revokeInvitation': async ({ id }, rest) => void (await rest.delete(`/v1/orgs/invitations/${seg(id)}`)),
  'members.notJoined': async (_p, rest) => {
    const answer = obj(await rest.get('/v1/teams/pending?by=person'))
    return {
      canSend: answer.invitations !== 'not_configured',
      people: list(answer.people).flatMap((one) =>
        str(one.email) ? [{ email: str(one.email), home: str(one.home), teams: list(one.teams).map((team) => ({ slug: str(team.slug), name: str(team.name) || str(team.slug), lead: team.role === 'lead' })) }] : [],
      ),
    }
  },
  'members.dropNotJoined': async ({ email }, rest) => list(await rest.delete(`/v1/teams/pending?email=${seg(email)}`), 'cancelled').length,
  'members.seatsGranted': async (_p, rest) => obj(await rest.get('/v1/orgs/seats').catch(() => null)).source === 'grant',
  'members.setRole': async ({ userId, role }, rest) => void (await rest.post(`/v1/orgs/members/${seg(userId)}/role`, { role })),
  'members.remove': async ({ userId }, rest) => void (await rest.delete(`/v1/orgs/members/${seg(userId)}`)),
  'members.makeOwner': async ({ userId }, rest) => void (await rest.post('/v1/orgs/owner', { userId })),
  'members.domains': async (_p, rest) =>
    list(await rest.get('/v1/orgs/domains'), 'domains', 'data').map((one) => ({ id: str(one.id), domain: str(one.domain), mode: str(one.enrollmentMode), verified: bool(one.verified), pending: num(one.pendingInvitations) ?? 0 })),
  'members.addDomain': async ({ domain, mode }, rest) => void (await rest.post('/v1/orgs/domains', { domain, enrollmentMode: mode })),
  'members.removeDomain': async ({ id }, rest) => void (await rest.delete(`/v1/orgs/domains/${seg(id)}`)),
  'members.presenceSettings': async (_p, rest) => ({ visible: obj(await rest.get('/v1/presence/settings')).showOnline !== false }),
  'members.setPresence': async ({ visible }, rest) => void (await rest.put('/v1/presence/settings', { showOnline: visible })),
})
