import type { Audience, Sharing } from '@shared/rest/pages'
import type { SessionSharing, ShareAsk, SharedNow } from '@shared/rest/share'

// Who a session is shared with, in words, and what a choice sends. Rules of the website's share-dialog.tsx.

export interface Choice {
  audience?: Audience
  /** By short name. */
  teams: readonly string[]
  /** Members, by email. */
  people: readonly string[]
  /** People outside: emails as they were typed. */
  typed: string
  /** Of `expiries`: `7d`, `never`, or `current`, the end that the open link has. */
  expiry: string
  allowContinue: boolean
}

export const isOutside = (audience: Audience | undefined) => audience === 'external' || audience === 'public'

/** What the form starts with: how it is shared now, or nobody chosen. */
export const startsWith = (now: SharedNow | undefined, expiry: string): Choice => ({
  audience: now?.audience,
  teams: now?.teams ?? [],
  people: now?.audience === 'people' ? now.people : [],
  typed: now?.audience === 'external' ? now.people.join(', ') : '',
  expiry,
  allowContinue: now?.allowContinue ?? false,
})

export function emailsIn(text: string): { emails: string[]; wrong: string[] } {
  const parts = [...new Set(text.split(/[\s,;]+/).flatMap((part) => (part ? [part.toLowerCase()] : [])))]
  const isEmail = (part: string) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(part)
  return { emails: parts.filter(isEmail), wrong: parts.filter((part) => !isEmail(part)) }
}

/** What to send, or why it can't be sent yet. */
export function askOf(choice: Choice, sharing: Pick<SessionSharing, 'blocked' | 'now' | 'outsideMayContinue' | 'domains' | 'deniedDomains'>): ShareAsk | string {
  const { audience } = choice
  if (!audience) return 'Choose who can open it.'
  const why = sharing.blocked[audience]
  if (why) return why
  const ask: ShareAsk = { audience, allowContinue: choice.allowContinue && (sharing.outsideMayContinue || !isOutside(audience)), replace: true }
  if (audience === 'teams') return choice.teams.length ? { ...ask, teams: [...choice.teams] } : 'Choose at least one team.'
  if (audience === 'people') return choice.people.length ? { ...ask, people: [...choice.people] } : 'Choose at least one person.'
  if (audience === 'external') {
    const { emails, wrong } = emailsIn(choice.typed)
    if (wrong.length) return `Not an email address: ${wrong.join(', ')}`
    const refused = emails.find((email) => {
      const domain = email.split('@')[1]!
      const matches = (rule: string) => domain === rule.toLowerCase() || domain.endsWith('.' + rule.toLowerCase())
      return sharing.deniedDomains.some(matches) || (sharing.domains.length && !sharing.domains.some(matches))
    })
    if (refused) return `Your organization does not allow sharing with ${refused}.`
    return emails.length ? { ...ask, people: emails } : 'Enter at least one email address.'
  }
  if (audience === 'public') return { ...ask, ...endOf(choice.expiry, sharing.now) }
  return ask
}

const endOf = (expiry: string, now: SharedNow | undefined): Pick<ShareAsk, 'expiresAt' | 'expiresIn'> => {
  if (expiry === 'current') return now?.expiresAt ? { expiresAt: now.expiresAt } : {}
  return expiry === 'never' ? {} : { expiresIn: expiry }
}

/** The same people, with what the session says now. Earlier versions stay open: that is what "latest" is on the website. */
export const latestOf = (now: SharedNow, expiry: string): ShareAsk => ({
  audience: now.audience,
  allowContinue: now.allowContinue,
  ...(now.audience === 'teams' && { teams: now.teams }),
  ...((now.audience === 'people' || now.audience === 'external') && { people: now.people }),
  ...(now.audience === 'public' && endOf(expiry, now)),
})

const few = (names: readonly string[], more: string) => (names.length === 0 ? 'nobody' : names.length <= 2 ? names.join(' and ') : `${names.length} ${more}`)

/** "Anyone at Acme", "Platform and Core", "3 people". */
export function whoOf({ audience, teams, people }: { audience: Audience; teams: readonly string[]; people: readonly string[] }, { org, teams: known, people: members }: Pick<Sharing, 'org' | 'teams' | 'people'>): string {
  const name = (list: Sharing['teams'], id: string) => list.find((one) => one.id === id)?.label ?? id
  if (audience === 'org') return `Anyone at ${org || 'your organization'}`
  if (audience === 'public') return 'Anyone with the link'
  if (audience === 'teams') return few(teams.map((id) => name(known, id)), 'teams')
  return few(people.map((id) => name(members, id)), audience === 'external' ? 'people by email' : 'people')
}

export const KIND: Record<Audience, string> = { org: 'Organization', teams: 'Teams', people: 'People', external: 'People by email', public: 'Anyone with the link' }
