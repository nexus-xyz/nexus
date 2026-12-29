import { matches } from '@shared/view-models/find'
import type { Availability, Connection, Connector, ConnectorRequest } from '@shared/rest/connections'

// Where a connector sits and how its row reads. The access rules are GPUI's (crates/nexus-desktop-pages/src/connectors/
// shelves.rs). It has eight shelves; here the row says what sets it apart from the others on its shelf.

export type Shelf = 'connected' | 'byOrg' | 'discover' | 'unavailable' | 'preview'
export const SHELVES: { id: Shelf; title: string; note?: string }[] = [
  { id: 'connected', title: 'Connected' },
  { id: 'byOrg', title: 'Provided by your organization', note: "Agents can already use these. You don't need to connect anything." },
  { id: 'discover', title: 'Available' },
  { id: 'unavailable', title: 'Not available to you' },
  { id: 'preview', title: 'In preview', note: "These aren't available here yet. Your accounts are saved but not used." },
]

const personal = (connector: Connector) => connector.connects.includes('user')

/** Whether an account can be added here: by the service's sign-in, or with a key. Neither, when this Gateway has no app at the service. */
export const canConnect = ({ oauth, fields }: Pick<Connector, 'oauth' | 'fields'>) => oauth || fields.length > 0
export const noWay = (connector: string) => `${connector} sign-in isn't set up here yet, so you can't connect an account.`

/**
 * `mine`: the person's own accounts for it. `own`: they may manage their own. `byOrg`: the organization shares one. Null: not theirs to see.
 * Access that was refused or not checked wins over a saved account.
 */
export function shelfOf(connector: Connector, mine: readonly Connection[], own: boolean, byOrg = false): Shelf | null {
  if (!connector.offered) return own && (mine.length || byOrg) ? 'preview' : null
  if (connector.usable !== 'yes' || (personal(connector) && !own)) return 'unavailable'
  if (mine.length) return 'connected'
  return byOrg || !personal(connector) ? 'byOrg' : 'discover'
}

/** `own`: they may manage accounts of their own. */
export function statusOf(connector: Connector, accounts: readonly Connection[], own = true): { text: string; tone: 'success' | 'warning' | 'neutral' } | null {
  if (!connector.offered) return null
  if (connector.usable === 'no') return { text: 'Turned off', tone: 'neutral' }
  if (connector.usable === 'unknown') return { text: "Couldn't check access", tone: 'neutral' }
  if (personal(connector) && !own) return { text: 'Personal accounts off', tone: 'neutral' }
  if (accounts.some((a) => a.status === 'needs_reconnect')) return { text: 'Reconnect needed', tone: 'warning' }
  const suspended = accounts.filter((a) => a.status === 'suspended').length
  if (suspended) return { text: suspended === accounts.length ? 'Suspended' : `${suspended} of ${accounts.length} suspended`, tone: 'warning' }
  if (accounts.length) return { text: accounts.length === 1 ? 'Connected' : `${accounts.length} accounts`, tone: 'success' }
  return null
}

/** Whose account it is. Two accounts can have the same name, so the name alone does not say it. */
export const ownerOf = (account: Connection, org: string, alone = false) => (alone ? 'Only you' : account.scope === 'org' ? `Shared by ${org}` : `Only you, in ${org}`)

/** The question before an account goes. `shares`: the organization has one for this connector too, which stays. */
export function disconnectAsk(connector: string, account: Connection, org: string, { alone = false, shares = false } = {}): { title: string; body: string } {
  if (account.scope === 'org' && !alone) return { title: `Disconnect ${org}'s ${connector} account?`, body: `This removes ${account.label} for everyone in ${org} who uses it, not only for you.` }
  return { title: `Disconnect your ${connector} account?`, body: `This removes ${account.label} for you only.${shares ? ` The account that ${org} shares stays connected.` : ''}` }
}

export const LEVELS = [
  { value: 'disabled', label: 'Off' },
  { value: 'available', label: 'Personal accounts only' },
  { value: 'enabled_for_all', label: 'Everyone' },
]
/** The access to choose from: what Gateway would save, or all when it does not say. The one set now always shows, and cannot be picked again when it is no choice any more. */
export const levelsFor = ({ availability, choices }: Pick<Availability, 'availability' | 'choices'>) =>
  !choices ? LEVELS : LEVELS.filter(({ value }) => choices.includes(value) || value === availability).map((level) => ({ ...level, disabled: !choices.includes(level.value) }))

export type Group = 'on' | 'off' | 'preview'
/** The organization's page: the same connectors, by who can use them. */
export const GROUPS: { id: Group; title: string; note?: string }[] = [
  { id: 'on', title: 'On' },
  { id: 'off', title: 'Off', note: 'Nobody can use these until an owner or admin turns them on.' },
  { id: 'preview', title: 'In preview', note: "These aren't available here yet. Your choices are saved, and you can only turn them off." },
]
export const groupOf = (rule: Availability): Group => (!rule.offered ? 'preview' : rule.availability === 'disabled' ? 'off' : 'on')

export type Tab = 'all' | 'connected' | 'discover' | 'on' | 'off' | 'preview'
export const TAB_NAMES: Record<Tab, string> = { all: 'All', connected: 'Connected', discover: 'Available', on: 'On', off: 'Off', preview: 'Preview' }
/** The filter that a shelf or a group belongs to. */
export const tabOf = (place: Shelf | Group): Tab => (place === 'on' || place === 'off' || place === 'preview' ? place : place === 'connected' || place === 'byOrg' ? 'connected' : 'discover')

/** The categories there are, by name. Two spellings of one are one. */
export function categoriesOf(all: readonly Connector[]): string[] {
  const names = new Map<string, string>()
  for (const { category } of all) if (category && !names.has(category.toLowerCase())) names.set(category.toLowerCase(), category)
  return [...names.values()].sort((a, b) => a.localeCompare(b))
}

/** By name, by what it is for and by what it can do. Never by an account: who has one is not in the search. */
export const isFound = (connector: Connector, query: string, category = '') =>
  (!category || connector.category.toLowerCase() === category.toLowerCase()) && matches(query, [connector.name, connector.id, connector.category, connector.purpose, connector.about])

/** Those with an account to reconnect are first, then by name. */
export function inOrder<T extends { name: string; accounts: readonly Connection[] }>(all: readonly T[]): T[] {
  const late = (one: T) => (one.accounts.some((a) => a.status === 'needs_reconnect') ? 0 : 1)
  return [...all].sort((a, b) => late(a) - late(b) || a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))
}

/** Open requests wait for an answer; the rest show what was decided. */
export function splitRequests(all: readonly ConnectorRequest[]) {
  return { open: all.filter((one) => one.state === 'held'), decided: all.filter((one) => one.state !== 'held') }
}
