import { onSite } from './site'

// The address bar. In the installed app and on the fake the view is behind the `#`. On the website it is the path
// (siteBar.ts), as for any other page there, and the browser's own Back and Forward go through the views.

export interface AddressBar {
  /** The view it names now, such as `/session/cs_1`. Undefined: none. */
  read(): string | undefined
  /** Says the view. `new`: Back comes here again. */
  say(address: string, how: 'same' | 'new'): void
  /** Whether the website draws this one. */
  leaves(address: string): boolean
  /** False: the website draws this one, and it is open in a new tab. This tab stays. */
  enter(address: string): boolean
  /** Goes back or forward in the browser's own list, which then tells `follow`. False: there is none. */
  go(steps: 1 | -1): boolean
  /** The person used the bar, or the browser's Back and Forward: `steps` of them, or 0 for somewhere new. */
  follow(moved: (address: string, steps: number) => void): void
}

const hashBar: AddressBar = {
  read: () => location.hash.slice(1) || undefined,
  say(address) {
    if (location.hash.slice(1) !== address) history.replaceState(null, '', `${location.pathname}${location.search}#${address}`)
  },
  leaves: () => false,
  enter: () => true,
  go: () => false,
  follow: (moved) => window.addEventListener('hashchange', () => moved(location.hash.slice(1), 0)),
}

export const addressBar: AddressBar = onSite.bar ?? hashBar
