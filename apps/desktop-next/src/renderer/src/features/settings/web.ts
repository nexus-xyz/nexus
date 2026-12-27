import { failed } from '@/models/notices'
import { useSignedIn } from '@/models/account'
import { call } from '@/services/platform'
import { asWebsite } from '@shared/siteAddress'
import { uiUrlFor, webSite } from '@shared/webUrl'

/** Opens a page of Nexus on the web in a tab of its own: `open('/settings/cloud')` is that page of the person's organization, as the website draws it. */
export function useWeb() {
  const account = useSignedIn()
  const site = account && webSite(account.ui ?? uiUrlFor(account.gateway))
  const url = (path: string) => `${site}/app/${encodeURIComponent(account?.orgSlug ?? account?.org ?? '')}${path}`
  const openUrl = (href: string) => void call('app.openExternal', { url: href }).catch(failed("Couldn't open the browser"))
  return {
    /** The site itself, for pages that belong to no organization (the catalog). */
    site: site ?? '',
    url,
    /** The account page belongs to the person, not to an organization. */
    signInMethods: () => site && openUrl(`${site}/app/settings/account#account-methods`),
    /** A page outside the app: the catalog, the API reference. */
    openSite: (path: string) => site && openUrl(`${site}${path}`),
    open: (path: string) => site && openUrl(url(asWebsite(path))),
    openUrl,
  }
}
