import type { Connection } from './connections'
import { list, type Obj, obj, str } from './read'

// Did the right account come back from the sign-in at the service? Asked after the browser was opened for it. The rules
// are GPUI's (crates/nexus-desktop-pages/src/connectors/return_check.rs).

export type AccountScope = 'user' | 'org'

/** An account that agents can use now. */
export const works = (a: Connection) => a.status === 'active'

/**
 * Gateway's list of accounts, only when it is whole. A page can show a list with a gap in it, but a gap cannot prove
 * that an account came back, or that it is the only one with its name.
 */
export function wholeList(answer: unknown): Obj[] {
  const all = obj(answer).connections
  const rows = list(all)
  const named = (value: unknown) => !!str(value) && str(value).trim() === value
  const whole =
    Array.isArray(all) &&
    rows.length === all.length &&
    rows.every((r) => named(r.connector) && named(r.account) && (r.scope === 'user' || r.scope === 'org') && (r.status === 'active' || r.status === 'needs_reconnect') && (r.suspended === undefined || typeof r.suspended === 'boolean')) &&
    new Set(rows.map((r) => JSON.stringify([r.connector, r.scope, r.account]))).size === rows.length
  if (!whole) throw new Error('The list of accounts came back incomplete.')
  return rows
}

export interface Asked {
  connector: string
  scope: AccountScope
  /** The account that was to be reconnected. Without it: a new one. */
  reconnect?: string
  /** The accounts right before the browser opened. */
  before: readonly Connection[]
}

/** `right`: the account that was asked for works. `other`: another one does, and the one asked for still does not. */
export function returned({ connector, scope, reconnect, before }: Asked, now: readonly Connection[]): { is: 'right' | 'other'; account: Connection } | undefined {
  const here = (all: readonly Connection[]) => all.filter((a) => a.connector === connector && (a.scope === 'org') === (scope === 'org'))
  const known = new Map(here(before).map((a) => [a.account, works(a)]))
  const came = here(now).filter((a) => works(a) && !known.get(a.account))
  // To add one is to get one that was not there at all: an old one that works again is not it.
  const right = came.find((a) => (reconnect === undefined ? !known.has(a.account) : a.account === reconnect))
  const account = right ?? came[0]
  return account && { is: right ? 'right' : 'other', account }
}
