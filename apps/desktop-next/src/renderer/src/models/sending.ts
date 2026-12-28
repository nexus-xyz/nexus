import { samePerson, scopedStore } from './scope'

// Which drafts are being sent. A send can wait: for its files, for a session to start. The mark is not in the view, so
// leaving the box and coming back does not send the same words a second time.

/** `next`: the person pressed Send again meanwhile. What the box holds then follows. */
interface Sending {
  next?: { now: boolean }
}
export const useSending = scopedStore<Readonly<Record<string, Sending | undefined>>>(() => ({}))

/** A press of Send while the draft is on its way: true, and it follows. */
export function follows(draft: string, now: boolean): boolean {
  if (!useSending.getState()[draft]) return false
  useSending.setState({ [draft]: { next: { now } } })
  return true
}
/** The person left the box: what they pressed there does not go without them. */
export const letGo = (draft: string) => void (useSending.getState()[draft]?.next && useSending.setState({ [draft]: {} }))

/** Marks `draft` until `sent`, which never rejects, is through. Answers what follows. */
export async function sending(draft: string, sent: Promise<unknown>): Promise<Sending['next']> {
  const same = samePerson()
  useSending.setState({ [draft]: {} })
  await sent
  if (!same()) return undefined
  const next = useSending.getState()[draft]?.next
  useSending.setState({ [draft]: undefined })
  return next
}
