import { lazy } from 'react'

export { openAddress } from './web'
export { useServers } from './useServers'
/** The browser itself comes on first use: a session only needs the two above. */
export const BrowserWindow = lazy(() => import('./BrowserWindow').then((m) => ({ default: m.BrowserWindow })))
