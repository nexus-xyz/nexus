// The names by which the app knows Nexus's own parts in a session. Apart from the translator, which few need.

/** The feature of a write that waits for a yes. Whoever does not know it can only say no. */
export const WRITE_FEATURE = 'nexus-write'
export const WRITE_TOOL = 'nexus_write'
/** A step of Nexus's work, as a tool call. */
export const STEP = 'nexus_step'

/** The app asks Nexus to look for work it can take on: after the first run, and when the person presses "Look again".
 * It is no command that anybody types, so the session shows only the words after it. */
const FIND = '/find '
const [GETTING_STARTED, LOOK_AGAIN] = ['Getting started', 'Look again']
export const GETS_STARTED = `${FIND}${GETTING_STARTED}`
export const LOOKS_AGAIN = `${FIND}${LOOK_AGAIN}`
/** Undefined: another message. */
export const findOf = (text: string): string | undefined => ([GETS_STARTED, LOOKS_AGAIN].includes(text.trim()) ? text.trim().slice(FIND.length) : undefined)
/** A question as the service kept it, without its command. `first`: nothing was said before it. */
export const asFind = (message: string, first: boolean): string => ((first && message === GETTING_STARTED) || message === LOOK_AGAIN ? FIND + message : message)

/** When a morning look runs, where the person is. */
export const LOOK_AT = '09:00'
/** `09:00` as people say it. */
export const hourOf = (at: string) => at.replace(/^0/, '')

/** The name of the turn that the message with this key starts. Each tab knows it before any server answered. */
export const turnOfKey = (key: string) => `t_${key.replace(/[^A-Za-z0-9]/g, '').slice(0, 40)}`
