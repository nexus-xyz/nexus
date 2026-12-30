import type { World } from '../world'
import bots from './bots'
import cloud from './cloud-plans'

/** The same ChatGPT login is available for a personal bot and a new cloud session. */
export default { ...cloud, rest: { ...cloud.rest, ...bots.rest, features: { bots: true, botChatgpt: true, agentSessionAudit: true } } } satisfies World
