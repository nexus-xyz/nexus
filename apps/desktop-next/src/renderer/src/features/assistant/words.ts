import { connectorName } from '@/lib/names'
import type { ApprovalsView, PrivacyView, Rule, Target, TrustLevel, Watch } from '@shared/nexus-agent/settings'
import { type Allowed, type Decided, type Login, type LoginAsk, MANAGER, type Merchant, type VaultUse } from '@shared/nexus-agent/vault'

// What the pages of Nexus say (crates/nexus-assistant/src/agent_{approvals,trust,privacy,watches}.rs). The rules are the
// agent service's: these words only tell them, so none may promise less asking than there is. `alone`: a personal account,
// where no organization is there to be named.

/** `$50`, or `$49.99`. */
export const dollars = (amount: string) => `$${amount.replace(/\.00$/, '')}`

export const mostLine = (max: string, alone: boolean) => (alone ? `The most is ${dollars(max)}.` : `Your organization allows ${dollars(max)} at most.`)

/** What a person typed as a limit: the amount to send, or what is wrong with it. */
export function spendLine(typed: string, max: string, alone = false): { usd: string } | { wrong: string } {
  const text = typed.trim().replace(/^\$\s*/, '')
  if (!/^\d{1,7}(\.\d{1,2})?$/.test(text)) return { wrong: 'Enter an amount in dollars, such as 50 or 49.99.' }
  if (Number(text) > Number(max)) return { wrong: mostLine(max, alone) }
  return { usd: Number(text).toFixed(2) }
}

/** What it does alone, what it asks for in the session, and what only a person who is signed in confirms. */
export function tiers({ spendLimitUsd }: Pick<ApprovalsView, 'spendLimitUsd'>, alone = false) {
  const some = Number(spendLimitUsd) > 0
  return [
    {
      label: 'No approval needed',
      hint: 'Only you see it, or it can be undone.',
      items: ['Read mail, calendars and files', 'Draft replies, itineraries and carts', 'Set reminders and keep lists', 'Track packages and flights', 'Answer people it already works with for you'],
    },
    {
      label: 'Asks first',
      hint: 'You approve it in the session. "Allow always" skips the next one like it.',
      items: ['Send a message or reply to someone', 'Book a table, a ride or a meeting', ...(some ? [`Spend up to ${dollars(spendLimitUsd)}`] : []), 'Accept or decline invites', ...(alone ? [] : ['Share a file inside your organization']), 'Any other kind of change'],
    },
    {
      label: 'Always asks',
      hint: 'You confirm it in Nexus, signed in.',
      items: [some ? `Spend over ${dollars(spendLimitUsd)}, or when the amount isn't clear` : 'Spend anything', 'Book travel', 'Use a password', alone ? 'Share a file' : 'Share a file outside your organization', 'Delete, cancel or unsubscribe', 'Anything that cannot be undone'],
    },
  ]
}

const KINDS: Record<string, string> = { send: 'Send or reply', book: 'Book', spend: 'Spend', rsvp: 'Accept or decline invites', 'share-inside': 'Share inside your organization' }
export const ruleName = ({ kind }: Pick<Rule, 'kind'>) => KINDS[kind] ?? kind.replace(/^write:/, '')
export const ruleTo = ({ to }: Pick<Rule, 'to'>) => (to ? `To ${to}` : 'When it names no one')

export const LEVEL: Record<TrustLevel, { label: string; hint: string }> = {
  never: { label: 'Never', hint: 'Nexus never messages them.' },
  ask_first: { label: 'Ask first', hint: 'Every message waits for your approval.' },
  replies: { label: 'Replies', hint: 'Nexus can follow up without asking in a thread where it already wrote to them.' },
  trusted: { label: 'Trusted', hint: 'Nexus can message them without asking, once it has written to them before.' },
}

/** The accounts of one service stand together, the person's own first. The services keep their order. */
export function byService<T extends { connector: string; mine: boolean }>(accounts: readonly T[]): T[] {
  const services = [...new Set(accounts.map((one) => one.connector))]
  return services.flatMap((service) => accounts.filter((one) => one.connector === service).sort((a, b) => Number(b.mine) - Number(a.mine)))
}

const and = (names: readonly string[]) => new Intl.ListFormat('en', { type: 'conjunction' }).format(names)
const many = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
/** What "Revoke all access" will do, before it does. */
export function revokeBody({ links, linksError, accounts, accountsError }: PrivacyView): string {
  const mine = accounts.filter((one) => one.mine)
  return [
    linksError ? 'Ends every agent link you have.' : links.length ? `Ends your ${many(links.length, 'agent link')}: ${and(links.map(({ label }) => label))}.` : 'You have no agent links to end.',
    accountsError ? 'Disconnects every account of yours.' : mine.length ? `Disconnects your ${mine.length === 1 ? 'account' : 'accounts'}: ${and(mine.map((one) => `${connectorName(one.connector)} (${one.account})`))}.` : 'You have no accounts of your own to disconnect.',
    ...(accounts.length > mine.length ? ['Accounts of your organization stay connected.'] : []),
    'You can reconnect one at a time.',
  ].join(' ')
}
export const revokedText = ({ links, accounts, failed }: { links: number; accounts: number; failed: number }) => `Ended ${many(links, 'agent link')} and disconnected ${many(accounts, 'account')}.${failed ? ` ${failed} couldn't be ended. Try again.` : ''}`

// ---- Alerts

export const targetName = (target: Target) => (target.kind === 'spend' ? `Spend over ${dollars(target.over)}` : `${target.kind === 'pull' ? 'PR' : 'Issue'} #${target.number}`)
export function whenText(target: Target, every: boolean): string {
  if (target.kind === 'spend') return `Your AI spend today passes ${dollars(target.over)}${every ? ', once a day' : ''}`
  if (target.kind === 'pull') return every ? 'Each change, until it merges' : 'It merges or closes'
  return every ? 'Each change of state' : 'It changes state'
}
export const CADENCE = { often: 'As it happens', hourly: 'Every hour', daily: 'Once a day' } as const
export const alertLine = (watch: Watch) => (watch.ended ? 'Ended' : watch.paused ? 'Paused' : whenText(watch.target, watch.every))
export const firedText = (watch: Watch, { to }: { to: string }) => (watch.target.kind === 'spend' ? `Spend reached ${dollars(to)}` : ({ merged: 'Merged', closed: 'Closed', open: 'Reopened' }[to] ?? to))

// ---- Passwords and payment methods. Nothing fills in a password yet, so no line may say that something does.

const date = (at: string) => new Date(at).toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' })
export const allowedText = (allowed: Allowed) => (allowed === null ? 'Not allowed' : allowed.kind === 'each' ? 'Asks each time' : `Until ${date(allowed.until)}`)
export const loginFacts = ({ site, account, allowed, lastUsed, flag, source }: Login) => [
  site,
  ...(account ? [account] : []),
  ...(source ? [MANAGER[source]] : []),
  allowedText(allowed),
  lastUsed ? `Last used ${date(lastUsed)}` : 'Never used',
  ...(flag ? [flag === 'weak' ? 'Weak password' : 'Reused password'] : []),
]
export const stoppedText = (name: string, stopped: number) => `Nexus can no longer use ${name}. ${stopped === 0 ? 'Nothing was using it.' : `It stopped ${many(stopped, 'task')} that used it.`}`
export const decidedText = ({ name, site }: Pick<LoginAsk, 'name' | 'site'>, decided: Decided, until: string | null) =>
  decided === 'phone' ? 'Confirm with Face ID on your phone to finish.' : decided === 'declined' ? `Declined. Nexus will not use ${name}.` : `Approved. Nexus may use ${name} on ${site} ${until ? `until ${date(until)}` : 'once'}.`

const PER = { order: 'an order', ride: 'a ride', booking: 'a booking' }
export const merchantFacts = ({ amount, per, approval }: Merchant) =>
  approval === 'off' ? 'Nexus cannot pay here' : `${amount ? `Up to ${dollars(amount)} ${PER[per]}` : 'No limit of its own'} · ${approval === 'face_id' ? 'Face ID each time' : 'Asks first'}`

/** One cell. A text that a spreadsheet would run as a formula stays a text. */
const cell = (text: string | null) => `"${(text ?? '—').replace(/^(?=[=+\-@\t\r])/, "'").replaceAll('"', '""')}"`
export const usesCsv = (uses: readonly VaultUse[]) => ['When,What,With,Approved,Result', ...uses.map((use) => [use.at, use.what, use.with, use.approved, use.result].map(cell).join(','))].join('\n')
