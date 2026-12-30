import { agentName } from '@/lib/format'
import type { AgentRun } from '@shared/rest/analytics'
import type { Call } from '@shared/rest/usage'

// What the website says of an agent's session (nexus-kit agent-setup.ts `sessionPayer`, `resumeCommand`; usage/model-calls.ts
// `sourceOf`).

const PLANS: Record<string, string> = { claude: 'Claude plan', codex: 'ChatGPT plan', antigravity: 'Google AI plan', grok: 'Grok plan', opencode: 'Own provider' }
/** The launcher of each agent the `nexus` command starts, and its word for "go on with this one". */
const LAUNCHERS: Record<string, [string, string]> = { claude: ['claude', '--resume'], codex: ['codex', 'resume'], antigravity: ['agy', '--conversation'] }
const PLAIN = /^[A-Za-z0-9._-]+$/
export const PRODUCTS: Record<string, string> = { core: 'API', agents: 'Coding agents', chat: 'Chat' }
export const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1)

export const runAgent = (agent: string) => (agentName(agent) === 'The agent' ? agent : agentName(agent))

const FUNDED: Record<string, string> = { own_key: 'Own key', nexus_key: "Nexus's key", nexus_subsidy: 'Free start', nexus_credit: 'Credits', nexus_card: 'Card, after the call', nexus_invoiced: 'Invoice', org: 'The organization' }
/** What a call was paid from. A word that is not known here is shown as it is. */
export const fundedBy = (word: string) => FUNDED[word] ?? (word || 'The organization')

/** Where the cost of an agent on a person's own plan comes from. Only some agents report what they used. */
export const costSource = (agent: string) => ({ claude: 'Reported by the agent', codex: 'List price' })[agent] ?? 'Estimate'

/** Who paid. */
export function payer(run: Pick<AgentRun, 'agent' | 'via' | 'access'>): string {
  if (run.via === 'subscription') return PLANS[run.agent] ?? 'Own plan'
  if (run.via === 'ori') return 'Own OpenRouter account'
  if (run.access === 'byok') return "Organization's key"
  if (run.access === 'nexus') return 'Nexus key'
  return run.via === 'nexus' ? 'Through Nexus' : '–'
}

/** The command that goes on with an ended session, on the computer it ran on. */
export function resumeCommand(run: Pick<AgentRun, 'agent' | 'agentSessionId' | 'status' | 'via' | 'team'>): string | undefined {
  const launcher = LAUNCHERS[run.agent]
  if (!launcher || !run.agentSessionId || run.status === 'running') return undefined
  // It is pasted into a shell: an id or team that is not a plain word gets no command.
  if (!PLAIN.test(run.agentSessionId) || (run.team && !PLAIN.test(run.team))) return undefined
  const route = run.via === 'subscription' ? ' --subscription' : run.via === 'nexus' ? ' --gateway' : ''
  return `nexus ${launcher[0]}${route}${run.team ? ` --team ${run.team}` : ''} ${launcher[1]} ${run.agentSessionId}`
}

/** Where a call came from: the app's own sessions, a coding agent, or a part of Nexus. */
export function callSource(c: Pick<Call, 'product' | 'capability' | 'agentSessionId' | 'chatSessionId'>, agents: ReadonlyMap<string, string>): string {
  if (c.chatSessionId || c.product === 'chat') return 'Nexus session'
  const agent = agents.get(c.agentSessionId) || (c.product === 'agents' && agentName(c.capability) !== 'The agent' ? c.capability : '')
  if (agent) return runAgent(agent)
  return c.agentSessionId || c.product === 'agents' ? 'Coding agent' : capital(c.product || 'Other')
}
