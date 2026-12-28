// The names by which the app knows Nexus's own parts in a session. Apart from the translator, which few need.

/** The feature of a write that waits for a yes. Whoever does not know it can only say no. */
export const WRITE_FEATURE = 'nexus-write'
export const WRITE_TOOL = 'nexus_write'
/** A step of Nexus's work, as a tool call. */
export const STEP = 'nexus_step'

/** The name of the turn that the message with this key starts. Each tab knows it before any server answered. */
export const turnOfKey = (key: string) => `t_${key.replace(/[^A-Za-z0-9]/g, '').slice(0, 40)}`
