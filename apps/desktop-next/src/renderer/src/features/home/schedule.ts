import type { AgentStatus, ResolveSessionStartAnswer } from '@shared/nexus-kit/protocol/types'

/** The message box of a new schedule (NewSchedule.tsx). */
export const SCHEDULE = 'schedule'

export const EXAMPLES = ["Every weekday morning, review yesterday's changes and list what looks risky", 'Every Friday, update the packages and open a pull request', 'Twice a day, list the open issues that nobody answered'] as const

/**
 * What the agent gets. "Update the packages" alone would be done now. It is all in the message that the person sees, so
 * nothing is said to the agent behind their back. Their words come first, as the session is named by them.
 */
export const asSchedule = (words: string) => `${words}\n\nAdd this as a schedule, then ask me to turn it on. Don't do the work now.`

/**
 * The person's own plan pays when nobody chose who does: a schedule uses what its conversation runs on. Undefined: it
 * stays as the server says, such as for a pick of the person, or an agent with no plan signed in here.
 */
export function planFirst(answer: Pick<ResolveSessionStartAnswer, 'start' | 'choices'> | undefined, agents: readonly AgentStatus[] | undefined): { agent: string; provider: string } | undefined {
  const agent = answer?.start.agent.value
  if (!answer || !agent || answer.start.provider.from !== 'default') return undefined
  const provider = `subscription:${agent}:own`
  const signedIn = agents?.find((one) => one.agent === agent)?.accounts?.some(({ state }) => state === 'signedIn')
  return signedIn && answer.start.provider.value !== provider && answer.choices.provider.some(({ value }) => value === provider) ? { agent, provider } : undefined
}
