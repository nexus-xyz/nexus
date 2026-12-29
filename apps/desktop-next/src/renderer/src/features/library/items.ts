import { dayOf } from '@/lib/format'
import type { LibraryData, LibraryRow } from '@shared/rest/library'
import type { Canvas, Opened } from './opened'

// The parts of Artifacts, its types and its order.

export type Tab = 'recent' | 'yours' | 'shared' | 'org'
export const TABS: { id: Tab; label: string; /** Where there is no room. */ short: string }[] = [
  { id: 'recent', label: 'Recent', short: 'Recent' },
  { id: 'yours', label: 'Yours', short: 'Yours' },
  { id: 'shared', label: 'Shared with you', short: 'Shared' },
  { id: 'org', label: 'Organization', short: 'Organization' },
]
/** An organization of one person has nobody to share with. */
export const tabsFor = (personal: boolean) => TABS.filter(({ id }) => id !== 'org' || !personal)
/** Addresses of before. */
const WAS: Record<string, Tab> = { all: 'recent', drafts: 'yours', pages: 'yours', by: 'yours', with: 'shared' }
export const tabOf = (text: string | undefined): Tab => TABS.find((t) => t.id === text)?.id ?? WAS[text ?? ''] ?? 'recent'

export type Kind = 'site' | 'doc' | 'sheet' | 'board' | 'chat'
export type KindFilter = Kind | 'all'
/** The list does not say whether a page is a site, a deck or a design, so these are one. */
export const KINDS: { value: KindFilter; label: string }[] = [
  { value: 'all', label: 'All types' },
  { value: 'doc', label: 'Docs' },
  { value: 'site', label: 'Sites, slides, designs' },
  { value: 'sheet', label: 'Sheets' },
  { value: 'board', label: 'Whiteboards' },
  { value: 'chat', label: 'Sessions' },
]
export const kindOf = (row: LibraryRow): Kind => (!row.page ? 'chat' : row.format === 'md' ? 'doc' : row.format === 'sheet' ? 'sheet' : row.format === 'board' ? 'board' : 'site')
const NAMES: Record<Kind, string> = { site: 'Page', doc: 'Doc', sheet: 'Sheet', board: 'Whiteboard', chat: 'Session' }
/** `canvas`: what the page said it is, when it was open here. */
export const kindName = (row: LibraryRow, canvas?: Canvas): string => (kindOf(row) === 'site' && canvas ? { slides: 'Slides', design: 'Design' }[canvas] : NAMES[kindOf(row)])

/** Whether a page may run to draw its own picture. Another organization's page runs only when a person opens it. */
export const drawsItself = (row: LibraryRow) => kindOf(row) === 'site' && !!row.pageId && !row.revoked && (row.mine || !row.outside)

/** One name for a page, however it is listed. */
export const pageOf = (row: LibraryRow) => row.pageId || row.key

const REACH = { you: 0, some: 1, org: 2, link: 3 }
const newer = (a: LibraryRow, b: LibraryRow) => (a.updatedAt < b.updatedAt ? 1 : a.updatedAt > b.updatedAt ? -1 : 0)

/**
 * One row for each page: your own first, then the newest share that still works. Your own then says who else can open
 * it, which only its shares know.
 */
export function everyRow({ pages, withMe, byMe }: LibraryData): LibraryRow[] {
  const best = new Map<string, LibraryRow>()
  const widest = new Map<string, LibraryRow>()
  const rank = (row: LibraryRow) => (row.own ? 2 : row.revoked ? 0 : 1)
  for (const row of [...pages.rows, ...withMe.rows, ...byMe.rows].sort(newer)) {
    const id = pageOf(row)
    const held = best.get(id)
    if (!held || rank(row) > rank(held)) best.set(id, row)
    if (row.own || row.revoked || !row.mine) continue
    const wide = widest.get(id)
    if (!wide || REACH[row.reach] > REACH[wide.reach]) widest.set(id, row)
  }
  return [...best.values()]
    .map((row) => {
      const share = row.own ? widest.get(row.pageId) : undefined
      return share ? { ...row, reach: share.reach, audience: share.audience, link: share.link } : row
    })
    .sort(newer)
}

/** What an address opens. A share of your own page is that page: there you can share it and see its versions. */
export function foundAt({ pages, withMe, byMe }: LibraryData, open: string): LibraryRow | undefined {
  const row = [...pages.rows, ...withMe.rows, ...byMe.rows].find((one) => one.key === open || one.id === open)
  return (row?.mine && !row.own && pages.rows.find((one) => one.id === row.pageId)) || row
}

type Records = Readonly<Record<string, Opened | undefined>>
const openedAt = (row: LibraryRow, opened: Records) => opened[pageOf(row)]?.at ?? 0

/** What a tab holds. `searching`: Recent is where a person looks first, so a search there goes through everything. */
export function rowsIn(all: readonly LibraryRow[], tab: Tab, opened: Records, searching = false): LibraryRow[] {
  if (tab === 'yours') return all.filter((row) => row.mine)
  // A colleague's link that anyone can open was not given to this person by name either.
  const everyones = (row: LibraryRow) => !row.revoked && !row.outside && (row.reach === 'org' || row.reach === 'link')
  if (tab === 'org') return all.filter(everyones)
  if (tab === 'shared') return all.filter((row) => !row.mine && !everyones(row))
  const time = (row: LibraryRow) => openedAt(row, opened) || Date.parse(row.updatedAt) || 0
  return all
    .filter((row) => searching || openedAt(row, opened) > 0 || (row.mine && !row.revoked))
    .map((row) => ({ row, at: time(row) }))
    .sort((a, b) => b.at - a.at)
    .map(({ row }) => row)
}

export type Access = 'all' | 'you' | 'shared' | 'public' | 'stopped'
export const ACCESS: { value: Access; label: string }[] = [
  { value: 'all', label: 'Any access' },
  { value: 'you', label: 'Only you' },
  { value: 'shared', label: 'Shared' },
  { value: 'public', label: 'Public' },
  { value: 'stopped', label: 'Link turned off' },
]
export type Sort = 'new' | 'old' | 'name'
export const SORTS: { value: Sort; label: string }[] = [
  { value: 'new', label: 'Newest' },
  { value: 'old', label: 'Oldest' },
  { value: 'name', label: 'Name' },
]

export interface Look {
  query: string
  kind: KindFilter
  /** The name of who made it. Empty: anyone. */
  by: string
  access: Access
  sort: Sort
}
export const PLAIN: Look = { query: '', kind: 'all', by: '', access: 'all', sort: 'new' }

const wordsOf = (query: string) => query.toLowerCase().split(/\s+/).filter(Boolean)
const has = (row: LibraryRow, words: readonly string[]) => {
  const text = `${row.title} ${row.by} ${row.audience}`.toLowerCase()
  return words.every((word) => text.includes(word))
}
const accessOf = (row: LibraryRow): Access => (row.revoked ? 'stopped' : row.reach === 'you' ? 'you' : row.reach === 'link' ? 'public' : 'shared')
const names = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** The rows with every word of the search in the title or the people. */
export const search = (rows: readonly LibraryRow[], query: string) => {
  const words = wordsOf(query)
  return words.length ? rows.filter((row) => has(row, words)) : [...rows]
}
export function filtered(rows: readonly LibraryRow[], { query, kind, by, access, sort }: Look): LibraryRow[] {
  const found = search(rows, query).filter((row) => (kind === 'all' || kindOf(row) === kind) && (!by || row.by === by) && (access === 'all' || accessOf(row) === access || (access === 'shared' && accessOf(row) === 'public')))
  if (sort === 'old') return found.reverse()
  return sort === 'name' ? found.sort((a, b) => names.compare(a.title, b.title)) : found
}
/** Who made any of these: you first, then by name. */
export const makersOf = (rows: readonly LibraryRow[]): string[] => [...new Set(rows.map((row) => row.by).filter(Boolean))].sort((a, b) => (a === 'You' ? -1 : b === 'You' ? 1 : names.compare(a, b)))

/** "just now", "5m ago", "3h ago", "2d ago", "Dec 3", "Dec 3, 2025". */
export function agoOf(at: number, now: number): string {
  const minutes = Math.floor((now - at) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes}m ago`
  if (minutes < 1440) return `${Math.floor(minutes / 60)}h ago`
  if (minutes < 7 * 1440) return `${Math.floor(minutes / 1440)}d ago`
  const day = dayOf(new Date(at).toISOString())
  return new Date(at).getFullYear() === new Date(now).getFullYear() ? day.replace(/, \d{4}$/, '') : day
}
/** What happened to it last, as far as one can tell: opened on this device, or else changed. A share only knows when it was made. */
export function whenOf(row: LibraryRow, tab: Tab, opened: Records, now: number): string {
  const at = tab === 'recent' ? openedAt(row, opened) : 0
  if (at) return `Opened ${agoOf(at, now)}`
  const time = Date.parse(row.updatedAt)
  if (!time) return ''
  return `${row.own ? 'Edited' : row.revoked ? 'Turned off' : 'Shared'} ${agoOf(time, now)}`
}
