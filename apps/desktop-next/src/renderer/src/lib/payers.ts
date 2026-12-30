import type { AgentAccess } from '@shared/rest/agents'

// Who pays when a session does not run on the person's plan. Nexus credits pay for Nexus itself. Every other agent
// runs on the organization's own provider key, and where there is none its start is refused.

export const OWN_KEY = "Your organization's key"
/** What pays for `agent` through Nexus, as people read it. */
export const paidThroughNexus = (agent: string | null | undefined) => (!agent || agent === 'nexus' ? 'Nexus credits' : OWN_KEY)
/** The same in the middle of a sentence. */
export const throughNexus = (agent: string | null | undefined) => paidThroughNexus(agent).replace(/^Your/, 'your')
/** Whether there is a key for `agent`. Undefined: nobody said. */
export const hasKey = (access: AgentAccess | undefined, agent: string) => access?.agents.find((one) => one.agent === agent)?.routes?.find(({ route }) => route === 'gateway')?.available
