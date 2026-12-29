import { defineLater } from './api'

export interface Member {
  userId: string
  name: string
  email: string
  role: string
  spentUsd: number | null
  /** The name of the photo they uploaded; `members.photo` gets it. A new photo has a new name. Null: they have none. */
  photo: string | null
}
export interface Domain {
  id: string
  domain: string
  mode: string
  verified: boolean
  pending: number
}
export interface Invited {
  email: string
  status: string
  message: string
}
export interface Invitation {
  id: string
  email: string
  role: string
  sentAt: string
  /** Its link no longer works: sending it again makes a new one. */
  expired: boolean
}
/** Somebody in a team by their email, who has not joined the organization. */
export interface NotJoined {
  email: string
  teams: { slug: string; name: string; lead: boolean }[]
  /** The team that becomes theirs when they join, or empty. */
  home: string
}
/** The seats an invitation needs, where seats have a limit (nexus-client invite_seats.rs). */
export interface SeatNeed {
  needed: number
  canBuy: boolean
  perSeatUsd: string
  amountDueUsd: string
  interval: string
}
export type SeatRefusal = 'no_free_seat' | 'seats_need_billing' | 'payment_failed'
export interface InviteAnswer {
  results: Invited[]
  toSend: number | null
  seats: SeatNeed | null
  seatsAdded: number
  /** Gateway sent nothing because of seats. */
  refused?: SeatRefusal
  /** A send got no clear answer, so some may have gone out: what Nexus said. */
  unsure?: string
}
declare module './api' {
  interface RestApi {
    'members.list': { params: void; result: Member[] }
    /** A member's photo, by the name in the list, as a `data:` address. Null: there is none. */
    'members.photo': { params: { photo: string }; result: string | null }
    /** `dryRun` sends nothing and says what would happen. */
    'members.invite': { params: { emails: string[]; role: string; dryRun?: boolean; expect?: number; addSeats?: boolean }; result: InviteAnswer }
    /** `elsewhere`: the sign-in provider holds this server's invitations, so only the website lists them. */
    'members.invitations': { params: void; result: { elsewhere: boolean; list: Invitation[] } }
    /** A new link by email; the old one stops working. */
    'members.resendInvitation': { params: { id: string }; result: { status: string; message: string } }
    'members.revokeInvitation': { params: { id: string }; result: void }
    'members.notJoined': { params: void; result: { canSend: boolean; people: NotJoined[] } }
    /** Out of every team they were added to by email. The number of teams. */
    'members.dropNotJoined': { params: { email: string }; result: number }
    /** Whether Nexus itself sets the number of seats, so nobody here can buy one. */
    'members.seatsGranted': { params: void; result: boolean }
    /** The member's reset that waits, if any. */
    'members.setRole': { params: { userId: string; role: string }; result: void }
    'members.remove': { params: { userId: string }; result: void }
    'members.makeOwner': { params: { userId: string }; result: void }
    'members.domains': { params: void; result: Domain[] }
    'members.addDomain': { params: { domain: string; mode: string }; result: void }
    'members.removeDomain': { params: { id: string }; result: void }
    'members.presenceSettings': { params: void; result: { visible: boolean } }
    'members.setPresence': { params: { visible: boolean }; result: void }
  }
}

export default defineLater<'members'>(
  { 'members.list': true, 'members.photo': true, 'members.invite': true, 'members.invitations': true, 'members.resendInvitation': true, 'members.revokeInvitation': true, 'members.notJoined': true, 'members.dropNotJoined': true, 'members.seatsGranted': true, 'members.setRole': true, 'members.remove': true, 'members.makeOwner': true, 'members.domains': true, 'members.addDomain': true, 'members.removeDomain': true, 'members.presenceSettings': true, 'members.setPresence': true },
  // Only its pages need these, so they load with the first call.
  async () => (await import('./members/calls')).default,
)
