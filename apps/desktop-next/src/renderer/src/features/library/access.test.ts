import { expect, test } from 'vitest'
import type { PageShare } from '@shared/rest/pages'
import { expiries, linkOf, planOf, readAccess, suggest, whoIs, withMember } from './access'

const share = (id: string, more: Partial<PageShare>): PageShare => ({ id, audience: 'org', role: 'view', people: [], teams: [], version: 0, link: `/a/${id}`, expiresAt: '', ...more })
const org = share('org', {})
const ana = share('ana', { audience: 'people', people: ['ana@x.co', 'bo@x.co'] })
const team = share('team', { audience: 'teams', role: 'edit', teams: ['web'] })

test('the links of a page read as one list of who has access', () => {
  expect(readAccess([org, ana, team])).toEqual({
    general: { kind: 'org', role: 'view' },
    members: [{ kind: 'people', id: 'ana@x.co', role: 'view' }, { kind: 'people', id: 'bo@x.co', role: 'view' }, { kind: 'teams', id: 'web', role: 'edit' }],
  })
  expect(readAccess([])).toEqual({ members: [] })
  // An editor's link says nothing about what readers see.
  expect(readAccess([team, share('old', { audience: 'public', version: 2 })]).pin).toBe(2)
})

test('nothing changes: no link is made or ended', () => {
  const shares = [org, ana, team]
  expect(planOf(shares, readAccess(shares), 'never')).toEqual({ create: [], end: [] })
})

test('one more person makes only their link anew, and the others keep their address', () => {
  const shares = [org, ana]
  const plan = planOf(shares, withMember(readAccess(shares), 'people', 'cy@x.co', 'view'), 'never')
  expect(plan).toEqual({ create: [{ audience: 'people', role: 'view', people: ['ana@x.co', 'bo@x.co', 'cy@x.co'] }], end: ['ana'] })
})

test('another role moves a person to a link of that role, and no role ends theirs', () => {
  const shares = [ana]
  const access = readAccess(shares)
  expect(planOf(shares, withMember(access, 'people', 'bo@x.co', 'edit'), 'never').create).toEqual([{ audience: 'people', role: 'view', people: ['ana@x.co'] }, { audience: 'people', role: 'edit', people: ['bo@x.co'] }])
  const none = withMember(withMember(access, 'people', 'bo@x.co', undefined), 'people', 'ana@x.co', undefined)
  expect(planOf(shares, none, 'never')).toEqual({ create: [], end: ['ana'] })
})

test('a fixed version is for readers only', () => {
  const access = { ...readAccess([org, team]), pin: 3 }
  expect(planOf([org, team], access, 'never')).toEqual({ create: [{ audience: 'org', role: 'view', version: 3 }], end: ['org'] })
})

test('a public link keeps its address until its end is changed', () => {
  const link = share('pub', { audience: 'public', expiresAt: '2027-01-01T00:00:00Z' })
  const access = readAccess([link])
  expect(planOf([link], access, 'current')).toEqual({ create: [], end: [] })
  expect(planOf([link], withMember(access, 'teams', 'web', 'view'), 'current').end).toEqual([])
  expect(planOf([link], access, '7d')).toEqual({ create: [{ audience: 'public', role: 'view', expiresIn: '7d' }], end: ['pub'] })
})

test("the end of a public link stays within the organization's rule", () => {
  const values = (expiry: { maxDays?: number; required: boolean }, shares: PageShare[] = []) => expiries({ expiry, shares }).map(({ value }) => value)
  expect(values({ required: false })).toEqual(['never', '1d', '7d', '30d', '90d', '365d'])
  expect(values({ maxDays: 14, required: true })).toEqual(['1d', '7d', '14d'])
  expect(values({ maxDays: 7, required: true }, [share('p', { audience: 'public', expiresAt: '2027-01-01T00:00:00Z' })])).toEqual(['current', '1d', '7d'])
})

const known = { people: [{ id: 'ana@x.co', label: 'Ana Lima' }, { id: 'me@x.co', label: 'Me' }], teams: [{ id: 'web', label: 'Website' }], me: { name: 'Me', email: 'me@x.co' } }
test('typed words are a person, a team, an email outside, or nobody', () => {
  expect(whoIs(' ana lima ', known)).toEqual({ kind: 'people', id: 'ana@x.co' })
  expect(whoIs('WEB', known)).toEqual({ kind: 'teams', id: 'web' })
  expect(whoIs('Jo@Partner.test', known)).toEqual({ kind: 'external', id: 'jo@partner.test' })
  for (const words of ['', 'jo', 'jo at partner', '@']) expect(whoIs(words, known)).toBeUndefined()
})
test('suggestions leave out yourself and who has access', () => {
  expect(suggest('e', known, { members: [] }).map(({ id }) => id)).toEqual(['web'])
  expect(suggest('a', known, { members: [] }).map(({ id }) => id)).toEqual(['ana@x.co'])
  expect(suggest('a', known, { members: [{ kind: 'people', id: 'ana@x.co', role: 'view' }] })).toEqual([])
})
test('the link to copy is the one that lets the most people in', () => {
  expect(linkOf([ana, org])).toBe('/a/org')
  expect(linkOf([ana])).toBe('/a/ana')
  expect(linkOf([])).toBe('')
})

const guests = share('guests', { audience: 'external', people: ['jo@partner.test', 'kim@partner.test'] })
test('people outside come and go on the link that they have', () => {
  const access = readAccess([org, guests])
  expect(planOf([org, guests], withMember(access, 'external', 'lee@partner.test', 'view'), 'never')).toEqual({ create: [], end: [], people: { id: 'guests', grant: ['lee@partner.test'], remove: [] } })
  const fewer = withMember(access, 'external', 'kim@partner.test', undefined)
  expect(planOf([org, guests], fewer, 'never')).toEqual({ create: [], end: [], people: { id: 'guests', grant: [], remove: ['kim@partner.test'] } })
  // Gateway keeps one person on such a link, so the last one ends it.
  expect(planOf([org, guests], withMember(fewer, 'external', 'jo@partner.test', undefined), 'never')).toEqual({ create: [], end: ['guests'] })
})
test('another version for readers is a new link, for people outside too', () => {
  const plan = planOf([guests], { ...readAccess([guests]), pin: 2 }, 'never')
  expect(plan).toEqual({ create: [{ audience: 'external', role: 'view', people: ['jo@partner.test', 'kim@partner.test'], version: 2 }], end: ['guests'] })
})
