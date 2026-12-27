import type { Prompt } from '@/models/sessions'
import { isQuestion } from './questions'

/** What an app has to offer to answer it. */
export const featureOf = (prompt: Prompt): string | undefined => prompt.feature ?? undefined

/** The app answers a Browser tool by itself, or asks in its own card (features/browser). A bare name tells it too. */
export const forPerson = (prompt: Prompt): boolean => featureOf(prompt) !== 'browser' && !/^browser_[a-z_]+$/.test(prompt.ask?.tool ?? '')

/** The agent wants a password or a key. Only a private field takes it. */
export const isSecret = (prompt: Prompt): boolean => featureOf(prompt) === 'secret'

export const isPlan = (prompt: Prompt): boolean => prompt.ask?.tool === 'ExitPlanMode' && typeof prompt.ask.input.plan === 'string'
export const planOf = (prompt: Prompt): string => String(prompt.ask?.input.plan ?? '')

/** `mcp__linear__list_issues` is the tool `list_issues` of the server `linear`. */
export function serverOf(tool: string): { name: string; tool: string } | undefined {
  const [, name, rest] = /^mcp__(.+?)__(.+)$/.exec(tool) ?? []
  return name && rest ? { name, tool: rest.replace(/_/g, ' ') } : undefined
}

/** A request to do something waits. Escape beside it is not a "no", and must not end the turn either. */
export const asksToAct = (prompts: readonly Prompt[]): boolean => prompts.some((one) => forPerson(one) && !isQuestion(one) && !isPlan(one) && !isSecret(one))
