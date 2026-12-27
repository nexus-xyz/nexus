import { scopedStore } from '@/models/scope'
import { type Look, PLAIN, type Tab } from './items'

// How a person left Artifacts, for when they come back from one: the search, the filters, and where each tab was.

export const useLook = scopedStore<Look & { tops: Partial<Record<Tab, number>> }>(() => ({ ...PLAIN, tops: {} }))
/** Another look at the list begins at its top. */
export const setLook = (look: Partial<Look>) => useLook.setState({ ...look, tops: {} })
export const keepTop = (tab: Tab, top: number) => useLook.setState(({ tops }) => ({ tops: { ...tops, [tab]: top } }))
