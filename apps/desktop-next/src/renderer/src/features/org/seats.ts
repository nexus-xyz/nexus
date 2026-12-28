import type { SeatNeed } from '@shared/rest/members'

// The words for the seats an invitation needs (nexus-client invite_seats.rs).

export const CARD_DECLINED = 'The card was declined. Nothing changed.'

/** Why nobody here can add the seats. */
export const blocked = (canBill: boolean, granted: boolean) =>
  granted ? "Your plan's seats are all in use. Contact us to add seats." : canBill ? "Your plan can't add seats right now. Check Billing." : 'No seat is free. Ask an owner to add seats.'

const price = (amount: string) => {
  const value = Number(amount)
  return amount === '' || !Number.isFinite(value) ? '' : `$${Number.isInteger(value) ? value : value.toFixed(2)}`
}

export const buyTitle = (needed: number) => (needed === 1 ? 'Add a seat to invite' : `Add ${needed} seats to invite`)
export const buyAction = (needed: number) => (needed === 1 ? 'Add seat and invite' : `Add ${needed} seats and invite`)

/** Who joins, then what it takes, the cost last. Every amount is the server's. */
export function buyBody(emails: readonly string[], role: string, need: SeatNeed) {
  const needed = Math.max(1, need.needed)
  const who = emails.length === 1 ? `${emails[0]} joins as ${role === 'admin' ? 'an admin' : 'a member'}.` : `${emails.length} people join as ${role === 'admin' ? 'admins' : 'members'}.`
  const due = Number(need.amountDueUsd)
  const today = need.amountDueUsd === '' || !Number.isFinite(due) ? 'a prorated amount today' : due > 0 ? `$${due.toFixed(2)} today` : ''
  const seat = price(need.perSeatUsd)
  const each = seat && need.interval ? `${seat} a ${need.interval}${needed === 1 ? '' : ' for each'}` : ''
  const cost = [today, each].filter(Boolean).join(', then ')
  return `${who} That needs ${needed} more ${needed === 1 ? 'seat' : 'seats'}${cost ? `: ${cost}` : ''}.`
}

/** What happened to one email, in a few words. */
export function resultWords(status: string) {
  if (status === 'sent') return 'Invitation sent'
  if (status === 'already_invited') return 'Already invited'
  if (status === 'already_member') return 'Already a member'
  if (status === 'not_signed_in') return 'Already in the organization, not signed in yet'
  if (status === 'removed') return 'Removed before. Recover them with nexus members recover.'
  if (status === 'would_invite') return 'Not sent'
  return 'Not sent'
}

export const invitations = (n: number) => `${n} ${n === 1 ? 'invitation' : 'invitations'}`
