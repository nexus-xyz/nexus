import { tool } from '../data'
import type { World } from '../world'
import talk from './bots-talk'

// A stored conversation has no Agents tab to open for the rest of the group.
const bots = talk.rest.bots
const agents = ['Check builds', 'Read reviews', 'List issues', 'Check releases', 'Read labels'].flatMap((description, i) =>
  tool('Task', { description, subagent_type: 'Explore' }, i === 0 ? 'Build unavailable.' : 'Done.', i === 0),
)
const logs = { ...bots.logs, cs_talk_4: [...bots.logs.cs_talk_4, ...agents] }

export default { ...talk, rest: { ...talk.rest, bots: { ...bots, logs } } } satisfies World
