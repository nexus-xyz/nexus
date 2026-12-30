import { scopedStore } from './scope'

// Incognito: a chat or session that keeps nothing after it closes (features/incognito). This device keeps none of its
// words either: an entry of `kept` (./kept.ts) that is private stays in this window's memory only.

/** How the page turns: a wipe from the button, or one short fade for the keyboard. */
export type Turn = 'wipe' | 'fade'

interface State {
  on: boolean
  turn: Turn
  /** Where the wipe starts, in the window: the centre of the button that was pressed. */
  origin?: { x: number; y: number }
}

/** Off again for the next person, and after a sign-out. */
export const useIncognito = scopedStore<State>(() => ({ on: false, turn: 'wipe' }))

/** The boxes of a new chat or session: while incognito is on, what is typed there is private. */
const NEW = ['home', 'ask']
/** Private ids: the box of an incognito chat, and the sessions that started incognito. */
export const CHAT_BOX = 'incognito'
const held = new Set<string>([CHAT_BOX])

export function setIncognito(on: boolean, how: Pick<State, 'turn' | 'origin'> = { turn: 'wipe' }) {
  useIncognito.setState({ on, ...how })
}
export const holdPrivate = (id: string) => void held.add(id)
export const releasePrivate = (id: string) => void held.delete(id)
/** The sessions that started incognito in this window. */
export const privateSessions = () => [...held].filter((id) => id !== CHAT_BOX)

/** A value that says it is about an incognito start: its args, its start or its spec carry `incognito: true`. */
function says(value: unknown): boolean {
  const one = value as { incognito?: unknown; args?: unknown; start?: unknown; sent?: unknown; spec?: { chosen?: unknown } } | null
  if (!one || typeof one !== 'object') return false
  return one.incognito === true || says(one.args) || says(one.start) || says(one.sent) || says(one.spec?.chosen)
}

/** Whether the entry `id` of a store of words, about `session`, may not be written on this device. */
export function isPrivate(id: string, session: string | undefined, value: unknown): boolean {
  if (held.has(id) || (session !== undefined && held.has(session))) return true
  if (useIncognito.getState().on && NEW.includes(id)) return true
  return says(value)
}
