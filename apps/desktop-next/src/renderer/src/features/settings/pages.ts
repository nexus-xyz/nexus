import { useSyncExternalStore } from 'react'
import { type Access, useAccess } from '@/models/access'
import { type SettingsSection, settingsSections } from '@/models/registry'
import { addressBar } from '@/services/address'
import { site } from '@/services/site'
import { addressesOf } from './find'
import { type Findable, rank } from './rank'
import { type NavRow, ROWS, type Scope, type WebPage } from './rows'

/** The section this window showed last: in all, and in each scope. */
export const shown = new Map<'last' | Scope, string>()

/** How often the open page was asked for again from the list: what is open on it (a team, a skill) closes. */
let turns = 0
const listeners = new Set<() => void>()
export const startOver = () => {
  turns++
  listeners.forEach((listener) => listener())
}
export const useTurns = () =>
  useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => void listeners.delete(listener)
    },
    () => turns,
  )

export interface Place {
  row: NavRow
  label: string
  /** Its page, or the tabs of it. */
  pages: SettingsSection[]
  /** What opens from a row at the page's foot, with a way back. */
  under: SettingsSection[]
  /** Its pages on the website. They need an account, and the search finds them all. */
  web: WebPage[]
}

/** The rows with a page to show this person, in order. */
export function layout(sections: readonly SettingsSection[], access: Access): Place[] {
  // Without an account there is no organization to set anything for.
  return ROWS.filter(({ scope }) => access.signedIn || scope === 'you').map((row) => {
    const mine = sections.filter((one) => one.row === row.id && (one.visible?.(access) ?? true)).sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
    return {
      row,
      label: (access.personal && row.alone) || row.label,
      pages: mine.filter((one) => one.under === undefined),
      under: mine.filter((one) => one.under !== undefined),
      web: access.signedIn ? (row.web ?? []).filter((one) => one.visible?.(access) ?? true) : [],
    }
  }).filter(({ pages }) => pages.length > 0)
}

/** A page is wide when any of its tabs this person sees is. One that opens from a row at its foot keeps its own. */
export const isWide = (place: Place | undefined, open: SettingsSection | undefined): boolean => {
  if (open?.under !== undefined) return !!open.wide
  return !!place?.pages.some((one) => one.wide)
}

/** The first page that opens without an account too. */
const FIRST = 'appearance'

/** Whether the website has this page and the app here does not draw it: it opens in a new tab. */
export const leaves = (section: string) => addressBar.leaves(`/settings?section=${section}`)

export function usePages(section?: string, row?: string) {
  const access = useAccess()
  const sections = settingsSections.use()
  const places = layout(sections, access)
  const all = places.flatMap((place) => [...place.pages, ...place.under])
  const asked = section ? addressesOf(section, row) : [{ section: shown.get('last') ?? FIRST, row }]
  const to = asked.find((one) => all.some(({ id }) => id === one.section))
  /** Another organization may not have the page for this person's role: then its first one. */
  const wantsOrg = ROWS.find(({ id }) => id === sections.find(({ id }) => id === asked[0]?.section)?.row)?.scope === 'org'
  const ofOrg = wantsOrg ? places.find(({ row }) => row.scope === 'org')?.pages[0] : undefined
  const open = to ? all.find(({ id }) => id === to.section) : (section || wantsOrg) && !access.known ? undefined : (ofOrg ?? all.find(({ id }) => id === FIRST))
  // The scope is known before the page is: what this person may see comes a moment later, and the list must not turn over.
  const rowId = open?.row ?? sections.find(({ id }) => id === asked[0]?.section)?.row
  const scope = ROWS.find(({ id }) => id === rowId)?.scope ?? 'you'
  return { access, places, all, open, scope, row: to?.row, place: places.find((one) => one.row.id === open?.row) }
}

/** What the search finds: a page, a setting on it, or a page of the website. */
export interface Hit {
  key: string
  label: string
  /** Where it is: `You › Advanced › Hooks`. */
  where: string
  to: { section: string; row?: string } | WebPage
}

export function search(places: readonly Place[], access: Access, query: string, whole = false): Hit[] {
  if (!query.trim()) return []
  const all = places.flatMap(({ row, label, pages, under, web }) => {
    const part = access.personal ? '' : row.scope === 'you' ? 'You' : access.orgName || 'Organization'
    const where = (...names: string[]) => [...new Set([part, ...names])].filter(Boolean).join(' › ')
    return [
      ...[...pages, ...under].flatMap((one, at): (Hit & Findable)[] => {
        // The first page is what the row is called. The others have a name of their own.
        const name = at === 0 ? label : one.label
        const seen = new Set<string>()
        return [
          { key: one.id, label: name, words: `${one.label} ${one.words ?? ''}`, on: at === 0 ? '' : label, shared: row.scope === 'org', where: where(...(at === 0 ? [] : [label])), to: { section: one.id } },
          ...[...(one.rows ?? []), ...((access.signedIn || !one.account) && one.finds ? one.finds() : [])]
            .filter((each) => (each.visible?.() ?? true) && !seen.has(each.anchor + each.label) && seen.add(each.anchor + each.label))
            .map((each) => ({ key: `${one.id}:${each.anchor}:${each.label}`, label: each.label, words: each.words, minor: each.minor, shared: row.scope === 'org', on: `${label} ${name}`, where: where(label, name), to: { section: one.id, row: each.anchor } })),
        ]
      }),
      ...web.map((one) => ({ key: `web:${one.id}`, label: one.label, words: one.words, on: label, shared: row.scope === 'org', where: where(label, site ? 'opens the website' : 'opens in your browser'), to: one })),
    ]
  })
  return rank(all, query, whole)
}

/** Reads what the search finds by name and no page has asked for yet: the connectors, the agents. */
export const prepare = (places: readonly Place[], access: Access) =>
  Promise.allSettled(places.flatMap(({ pages, under }) => [...pages, ...under].filter((one) => one.loads && (access.signedIn || !one.account)).map((one) => one.loads!())))
