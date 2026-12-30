import { mergeOnce } from '../once'
import type { RestHandlers } from './api'
import agents from './agents'
import board from './board'
import inbox from './inbox'
import me from './me'
import notices from './notices'
import orgs from './orgs'
import team from './team'

/** The calls that the first screen makes. In a browser the others come when they are used, or when the app is idle. */
export const firstHandlers: RestHandlers = mergeOnce([agents, board, inbox, me, notices, orgs, team])
