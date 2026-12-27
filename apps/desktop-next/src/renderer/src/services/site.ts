import type { AuthState } from '@shared/contract'
import type { Gateway } from '@shared/gateway'
import type { SiteBoot } from '@shared/siteBoot'
import type { AddressBar } from './address'
import type { SiteSession } from './platform/siteSession'

// The page on the Nexus website (docs/WEB.md). The website makes the document: it checks the sign-in and the
// organization first, and writes what this page needs to know into it. There is no token in it, and none comes later:
// the website adds it to each call on its own server, by the person's cookie.

function read(): SiteBoot | undefined {
  if (typeof document === 'undefined' || typeof window === 'undefined' || window.nexus) return undefined
  const text = document.getElementById('nexus-boot')?.textContent
  if (!text) return undefined
  const boot = JSON.parse(text) as SiteBoot
  if (boot.v !== 1 || !boot.org || !boot.person) throw new Error("There's a new version of Nexus. Reload the page to use it.")
  // The person's cookie goes with each call, so none may go anywhere else.
  for (const path of [boot.gateway, boot.core, boot.signIn, boot.signOut, ...(boot.publicPage ? [boot.publicPage] : []), ...(boot.board ? [boot.board] : []), ...(boot.agent ? [boot.agent] : []), ...(boot.links ?? []).map(({ path }) => path)]) if (!/^\/(?!\/)[^\\]*$/.test(path)) throw new Error('The website named an address of another site.')
  return boot
}

/** Undefined in the installed app, and in a browser on the fake. */
export const site = read()

/** Only the current organization knows its base. The website chooses the next one's at /app/<org>. */
export const orgPath = (org: string) => `${site && org !== site.org ? '/app' : site?.base ?? ''}/${encodeURIComponent(org)}`

/** Leaves the page for another one of the website, in this tab. */
export const leaveFor = (path: string) => location.assign(path)

/** The website's sign-in, which comes back to this very view. */
export const signInPath = () => `${site!.signIn}?redirect_url=${encodeURIComponent(`${location.pathname}${location.search}${location.hash}`)}`

/** What only the website's page needs. siteParts.ts puts it here before the app starts: the installed app does not carry it. */
export const onSite: {
  bar?: AddressBar
  session?(gateway: Pick<Gateway, 'account'>, tell: (auth: AuthState) => void): SiteSession
  signOut?(): Promise<never>
} = {}
