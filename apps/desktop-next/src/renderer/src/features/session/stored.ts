import { createContext } from 'react'

/** The rows under it come from a stored log, in a view that is not the session: no row may write to the session. */
export const Stored = createContext(false)

/** The rows under it are a side chat's, shown in the pane of this session. */
export const Beside = createContext<string | undefined>(undefined)
