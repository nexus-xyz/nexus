import type { Connection, Connector } from '@shared/rest/connections'
import { type AccountScope, works } from '@shared/rest/connectorConsent'

// The places where a person's work lives, as the first run offers them. One place can be several connectors: Google's one
// approval brings three.

export interface Source {
  id: string
  name: string
  about: string
  /** Its connectors, and what a person calls each. */
  parts: Record<string, string>
}
export const SOURCES: readonly Source[] = [
  { id: 'slack', name: 'Slack', about: 'Threads that wait for your answer', parts: { slack: 'Slack' } },
  { id: 'linear', name: 'Linear', about: 'Issues that are assigned to you', parts: { linear: 'Linear' } },
  { id: 'google', name: 'Google', about: 'Gmail, Calendar and Drive', parts: { gmail: 'Gmail', 'google-calendar': 'Calendar', 'google-drive': 'Drive' } },
]

export interface Standing {
  line: string
  connected: boolean
  /** The connectors that an approval is to bring, and whose accounts they can be, the best first. Empty: no button. */
  missing: string[]
  scopes: AccountScope[]
}
export interface May {
  own: boolean
  org: boolean
}

const names = new Intl.ListFormat('en-GB', { type: 'conjunction' })
const accountOf = (accounts: readonly Connection[], connector: string) => {
  const all = accounts.filter((one) => one.connector === connector && works(one))
  return all.find(({ scope }) => scope !== 'org') ?? all[0]
}
/** What stands beside the Nexus mark: every place with an account that works. */
export const joinedOf = (accounts: readonly Connection[]) => SOURCES.filter(({ parts }) => Object.keys(parts).some((part) => accountOf(accounts, part))).map(({ id }) => id)

/** Undefined: there is no such place here. */
export function standingOf({ about, parts }: Source, catalog: readonly Connector[], accounts: readonly Connection[], may: May): Standing | undefined {
  const here = catalog.filter((one) => one.id in parts && one.offered && (one.oauth || accountOf(accounts, one.id)))
  const has = here.flatMap(({ id }) => accountOf(accounts, id) ?? [])
  const open = here.filter((one) => one.usable !== 'no' && !accountOf(accounts, one.id))
  const scopes = (one: Connector): AccountScope[] => [...(one.connects.includes('user') && may.own ? (['user'] as const) : []), ...(one.connects.includes('org') && may.org ? (['org'] as const) : [])]
  const can = open.filter((one) => scopes(one).length)
  if (!here.length) return undefined
  const missing = can.map(({ id }) => id)
  const first = has[0]
  if (first && !missing.length) return { line: first.scope === 'org' ? `Connected to ${first.label}` : `Connected as ${first.label}`, connected: true, missing, scopes: [] }
  if (!can[0]) return { line: 'An owner or admin can connect it', connected: false, missing, scopes: [] }
  const said = (ids: string[]) => names.format(ids.map((id) => parts[id]!))
  // Several come with one approval, and that is for the person's own accounts.
  const whose = missing.length > 1 ? scopes(can[0]).slice(0, 1) : scopes(can[0])
  return { line: first ? `${said(missing)} ${missing.length > 1 ? "aren't" : "isn't"} connected yet` : Object.keys(parts).length > 1 ? said(missing) : about, connected: false, missing, scopes: whose }
}
