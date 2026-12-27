import { asWebsite, fromSite, owned, toSite } from '@shared/siteAddress'
import type { AddressBar } from './address'
import { orgPath, site } from './site'

// The address bar on the Nexus website (docs/WEB.md, "Addresses"). Only the website's page loads this (siteParts.ts).

/** The whole path of a view. Undefined: the app has the view, and the website no address for it. */
export function sitePath(address: string): string | undefined {
  const below = toSite(address)
  return site && below !== undefined ? `${orgPath(site.org)}${below}` : undefined
}

/** Whether the website leaves this view to the app. A view with no address there is the app's own. */
export function drawnHere(address: string): boolean {
  const below = toSite(address)
  return !site || below === undefined || owned(below, site.owns)
}

/** The view that the address bar names. Undefined: it is none of the app's. */
export function viewAt({ pathname, search, hash }: Pick<Location, 'pathname' | 'search' | 'hash'>): string | undefined {
  if (!site) return undefined
  const root = orgPath(site.org)
  if (pathname !== root && !pathname.startsWith(`${root}/`)) return undefined
  return fromSite(pathname.slice(root.length), search, hash)
}

/** How many views this tab went into, kept in each entry of the browser's list. */
let at = 0
export const pathBar: AddressBar = {
  read: () => viewAt(location) ?? '/',
  say(address, how) {
    const path = sitePath(address)
    if (path === undefined) return
    const now = `${location.pathname}${location.search}${location.hash}`
    if (how === 'new' && path !== now) history.pushState({ at: ++at }, '', path)
    else history.replaceState({ at }, '', path)
  },
  leaves: (address) => !drawnHere(address),
  enter(address) {
    if (drawnHere(address)) return true
    window.open(asWebsite(sitePath(address)!), '_blank', 'noopener')
    return false
  },
  go(steps) {
    history.go(steps)
    return true
  },
  follow(moved) {
    const state = (history.state as { at?: number } | null)?.at
    if (typeof state === 'number') at = state
    window.addEventListener('popstate', () => {
      const to = (history.state as { at?: number } | null)?.at
      const steps = typeof to === 'number' ? to - at : 0
      if (typeof to === 'number') at = to
      moved(viewAt(location) ?? '/', steps)
    })
  },
}
