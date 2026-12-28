import { app } from 'electron'
import { isNexusLink, MAX_WAITING, readLink } from '@shared/links'
import { log } from './log'
import { ask } from './windows'

// `nexus://` links. The system hands them to one app: the installed Nexus app keeps them until the person says
// otherwise in the settings. This app never takes them by itself.

const SCHEME = 'nexus'
/** Unpackaged, the system would call Electron itself. */
const possible = () => app.isPackaged

export const ownsLinks = () => possible() && app.isDefaultProtocolClient(SCHEME)
export function claimLinks(on: boolean) {
  if (!possible()) throw new Error('Only the installed app can open these links.')
  const done = on ? app.setAsDefaultProtocolClient(SCHEME) : app.removeAsDefaultProtocolClient(SCHEME)
  if (!done) throw new Error("Couldn't change this. Choose the app for nexus:// links in your system settings.")
}

/** The links of one launch. */
export const linksIn = (args: readonly string[]) => args.filter(isNexusLink).slice(0, MAX_WAITING)

export function openLinks(links: readonly string[]) {
  for (const link of links) {
    const read = readLink(link)
    // Never the link itself: a prompt can hold anything.
    log('info', `a link of kind ${read.kind}`)
    ask({ kind: 'link', link: read })
  }
}
