import type { ReviewCustomAgentAnswer } from '@shared/nexus-kit/protocol/types'
import { ask } from './change'
import { readAgain } from './ownAgents'

// What the person does with a proposal, and with one of their own agents. Not in the first load.

/** All of a proposal, as it is now. A later review replaces it, so an approval is always of the newest. */
export const reviewOwnAgent = (request: string): Promise<ReviewCustomAgentAnswer> => ask('local', 'reviewCustomAgent', { request })

export async function approveOwnAgent(review: string) {
  await ask('local', 'approveCustomAgent', { review }).finally(readAgain)
}
export const declineOwnAgent = (request: string) => ask('local', 'declineCustomAgent', { request })
/** Its running sessions stop, and none starts after it. */
export async function removeOwnAgent(agent: string) {
  await ask('local', 'revokeCustomAgent', { agent }).catch((error: Error & { code?: string }) => {
    if (error.code !== 'custom_agent_not_found') throw error
  }).finally(readAgain)
}
