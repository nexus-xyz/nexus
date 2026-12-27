import type { World } from '../world'
import world from './default'

// An ordinary day, on a cloud where a new session's machine takes its time (../slowStarts.ts). Nexus credits pay.

const claude = { agent: 'claude', name: 'Claude Code', install: 'npm i -g @anthropic-ai/claude-code', route: 'gateway', from: 'default', routes: [{ route: 'gateway', available: true, access: 'nexus' }] }
const start = { ...world.cloud.start, person: { ...world.cloud.start.person, provider: 'nexus' }, choices: { ...world.cloud.start.choices, provider: ['nexus'] } }
export default { ...world, cloud: { ...world.cloud, start }, pushesMachines: true, startStep: 1_500, rest: { ...(world as World).rest, agents: { agentSubscriptions: true, agents: [claude] } } } satisfies World
