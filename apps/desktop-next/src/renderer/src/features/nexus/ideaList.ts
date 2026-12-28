import type { Connection, Connector } from '@shared/rest/connections'

// What Nexus can do, in today's app under "Discover" (crates/nexus-desktop-core/src/agent_discover.rs). Its other parts
// have a page here already: what it does without asking is Permissions, and what it knows is Memory.

/** What to ask: a title, the message, and the connector that the answer needs. */
const IDEAS: readonly (readonly [title: string, line: string, connector?: string])[] = [
  ['Prepare a meeting', 'What is on my calendar tomorrow?', 'google-calendar'],
  ['Sort my inbox', 'Summarize my unread Gmail threads', 'gmail'],
  ['Draft a reply', 'Draft a polite reply that moves our Thursday meeting to Friday'],
  ['Catch up on work', 'List my open Linear issues', 'linear'],
  ['Find a document', 'Find the Notion page about onboarding', 'notion'],
  ['Check my AI spend', 'How much did I spend on AI last week?'],
  ['Check its memory', 'What do you remember about me?'],
]

/** The ideas that Nexus can answer here: one that needs a connector is there only where the person may use it. Without a catalog, only those that need none. */
export const ideasFor = (catalog: readonly Connector[] | undefined) =>
  IDEAS.filter(([, , needs]) => !needs || catalog?.some(({ id, offered, usable }) => id === needs && offered && usable === 'yes'))

const GIVES: Record<string, string> = {
  asana: 'List and track your open tasks',
  confluence: 'Find pages and answer from them',
  github: 'Your pull requests, issues and reviews',
  gitlab: 'Your merge requests and issues',
  gmail: 'Summarize your mail and draft replies',
  'google-calendar': 'Read your day and prepare your meetings',
  'google-drive': 'Find documents and answer from them',
  hubspot: 'Read your deals and contacts',
  jira: 'List and track your open issues',
  linear: 'List and track your open issues',
  notion: 'Find pages and answer from them',
  salesforce: 'Read your accounts and opportunities',
  slack: 'Read your channels and threads',
  zendesk: 'List your open tickets',
}

/** Accounts of their own that the person can still connect, in the catalog's order. */
export const toConnect = (catalog: readonly Connector[], accounts: readonly Connection[]) =>
  catalog
    .filter(({ id, offered, usable, connects }) => offered && usable === 'yes' && connects.includes('user') && !accounts.some((one) => one.connector === id && one.scope !== 'org'))
    .slice(0, 6)
    .map(({ id, name, purpose }) => ({ id, name, gives: GIVES[id] ?? purpose.replace(/\.$/, '') }))

/** What it reads. `org`: whose Nexus it is, and nothing for a personal account: the accounts are the person's own then. */
export const readsLine = (reads: readonly string[], org: string) => reads.length > 0 && `${org.trim() ? `${org.trim()}’s Nexus` : 'Nexus'} can read ${new Intl.ListFormat('en').format(reads)}.`
