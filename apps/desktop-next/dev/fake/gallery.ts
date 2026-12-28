import type { World } from './world'
import { START } from './data'

// Artifacts that look like an organization's own: many kinds, long names, other languages, many people. For the
// worlds `gallery*`. What is in them is in ./routes/library.ts (`insideOf`).

const ago = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
const PEOPLE = ['Ana Lima', 'Jonas Weber', 'Mei Tanaka', 'Priya Raman', 'Oluwaseun Adeyemi-Richardson', 'Łukasz Nowak']

type Kind = 'html' | 'jsx' | 'md' | 'sheet' | 'board' | 'chat'
/** Its name, its kind, and the picture that the server has of it (./posters). */
type One = [title: string, kind: Kind, poster?: string]
const MINE: One[] = [
  ['Spend dashboard', 'html', 'spend'],
  ['Launch plan', 'md'],
  ['2027 roadmap', 'jsx', 'roadmap'],
  ['Onboarding flow', 'board'],
  ['Team budget 2027', 'sheet'],
  ['First run screens', 'html', 'screens'],
  ['Notes from the interview with the people who run the warehouse in Rotterdam, second round', 'md'],
  ['Harbor & Pine', 'html', 'harbor'],
  ['A page with no picture yet', 'html'],
]
const THEIRS: One[] = [
  ['What customers told us', 'html', 'survey'],
  ['Q4 business review', 'jsx', 'review'],
  ['リリースノート 12月', 'md'],
  ['Why is sign-up slow for people who come from an invitation?', 'chat'],
  ['Service health', 'html', 'incident'],
  ['Vier Tage in Lissabon: Reiseplan für das Teamtreffen', 'html', 'lisbon'],
  ['Hiring plan', 'sheet'],
  ['خطة الإطلاق', 'md'],
  ['How a request travels', 'board'],
  ['Security review of the import step', 'md'],
]
const ofAll = [...MINE, ...THEIRS]
const nth = <T>(all: readonly T[], at: number) => all[at % all.length]!
const named = ([title, ...rest]: One, round: number): One => [round ? `${title}, part ${round + 1}` : title, ...rest]

/** `mine`, `given` (to the person by name) and `org` (to everyone) of each. */
export function gallery(mine: number, given: number, org: number): Pick<World, 'rest'> {
  const pages = Array.from({ length: mine }, (_, at) => {
    const [title, format, poster] = named(nth(MINE, at), Math.floor(at / MINE.length))
    return { id: `pag_m${at}`, title, format, latestVersion: 1 + ((at * 3) % 7), updatedAt: ago(1 + at * at * 1.7), poster }
  })
  const share = (id: string, one: One, hours: number, extra: object) => {
    const [title, format, poster] = one
    const page = format !== 'chat'
    return { id, kind: page ? 'page' : 'chat', ...(page ? { pageId: `pag_${id}`, pageFormat: format, pageVersion: 2, poster } : { version: 1 }), title, mine: false, external: false, status: 'active', createdAt: ago(hours), ...extra }
  }
  const theirs = (start: number, count: number, of: string, audience: object) =>
    Array.from({ length: count }, (_, at) => share(`${of}${at}`, named(nth(count > 40 ? ofAll : THEIRS, at + start), Math.floor(at / (count > 40 ? ofAll : THEIRS).length)), 3 + at * 9.5, { author: { name: nth(PEOPLE, at + start) }, audience, ...(of === 'g' && at === 1 && { external: true, organization: 'Northwind', viewerUrl: '/a/outside' }) }))
  const mineOut = [
    { ...share('s0', MINE[0]!, 8, { audience: { kind: 'public' }, publicUrl: 'https://nexus.example/a/tok' }), pageId: 'pag_m0', mine: true },
    { ...share('s1', MINE[1]!, 30, { audience: { kind: 'org' } }), pageId: 'pag_m1', mine: true },
    { ...share('s3', MINE[3]!, 40, { audience: { kind: 'people', people: ['ana@example.com', 'mei@example.com'] } }), pageId: 'pag_m3', mine: true },
    share('s9', ['Move the queue to its own service', 'chat'], 70, { audience: { kind: 'org' }, mine: true, author: { name: 'Sam Example' } }),
    share('s8', ['An old answer', 'chat'], 700, { audience: { kind: 'public' }, mine: true, author: { name: 'Sam Example' }, status: 'revoked', revokedAt: ago(400) }),
  ]
  return { rest: { pages, sharedWithMe: [...theirs(0, given, 'g', { kind: 'people', people: ['sam@example.com'] }), ...theirs(4, org, 'o', { kind: 'org' })], sharedByMe: mine > 3 ? mineOut : [] } }
}
export const signedIn = { cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] }, local: {} } satisfies World
