import { useEffect } from 'react'
import { ownPage, uiUrlFor, webSite } from '@shared/webUrl'
import { call } from '@/services/platform'
import { useSignedIn } from './account'
import { lookAtPlans, useKept } from './cloudPlans'
import { failed, notify } from './notices'

// Before a device uses the plans that Nexus's servers keep, its person says yes to it once, in Nexus on the web.

/** Opens the page where the person allows this device. Undefined: it is allowed, or needs no yes. The answer is read when they come back. */
export function useAllowDevice(): (() => void) | undefined {
  const page = useKept(({ view }) => view?.confirm)
  const account = useSignedIn()
  useEffect(() => {
    if (!page) return
    const again = () => lookAtPlans(true)
    window.addEventListener('focus', again)
    return () => window.removeEventListener('focus', again)
  }, [page])
  if (!page || !account) return undefined
  return () => {
    // The address comes from the server: only a page of the person's own Nexus is opened.
    const url = ownPage(page, webSite(account.ui ?? uiUrlFor(account.gateway)))
    if (url) void call('app.openExternal', { url }).catch(failed("Couldn't open the browser"))
    else notify("Couldn't open the page to allow this device", { tone: 'error', description: "Its address isn't on your Nexus site." })
  }
}
