import type { Write } from '@shared/nexus-agent/cards'
import { WRITE_FEATURE } from '@shared/nexus-agent/words'
import type { Prompt } from '@/models/sessions'
import { isQuestion } from './questions'

/** What an app has to offer to answer it. */
export const featureOf = (prompt: Prompt): string | undefined => prompt.feature ?? undefined

/** The app answers a Browser tool by itself, or asks in its own card (features/browser). A bare name tells it too. */
export const forPerson = (prompt: Prompt): boolean => featureOf(prompt) !== 'browser' && !/^browser_[a-z_]+$/.test(prompt.ask?.tool ?? '')

/** The agent wants a password or a key. Only a private field takes it. */
export const isSecret = (prompt: Prompt): boolean => featureOf(prompt) === 'secret'

/** A start in the cloud waits for the person's own plan. Nothing is allowed or denied: it goes on once the login is there. */
export const isSignIn = (prompt: Pick<Prompt, 'kind'>): boolean => prompt.kind === 'signIn'

export const isPlan = (prompt: Prompt): boolean => prompt.ask?.tool === 'ExitPlanMode' && typeof prompt.ask.input.plan === 'string'
export const planOf = (prompt: Prompt): string => String(prompt.ask?.input.plan ?? '')

/** A request to do something waits. Escape beside it is not a "no", and must not end the turn either. */
export const asksToAct = (prompts: readonly Prompt[]): boolean => prompts.some((one) => forPerson(one) && !isQuestion(one) && !isPlan(one) && !isSecret(one) && !isSignIn(one))

/** The row of its call can ask it. The others have a card of their own over the composer. */
export const inRow = (prompt: Prompt): boolean => !!prompt.ask && prompt.kind !== 'ui' && forPerson(prompt) && !featureOf(prompt) && !isQuestion(prompt) && !isPlan(prompt) && !isSecret(prompt) && !isSignIn(prompt)

/** The write that a prompt asks about. Undefined: it asks something else, or its event is not here. */
export const writeIn = (prompt: Prompt): Write | undefined => (prompt.feature === WRITE_FEATURE && prompt.ask?.input.card === prompt.requestId ? (prompt.ask.input as unknown as Write) : undefined)
