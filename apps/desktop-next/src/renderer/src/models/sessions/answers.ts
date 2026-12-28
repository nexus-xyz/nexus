import type { Decision } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { notify } from '../notices'
import { knownSession } from './lists'
import { inSession } from '../change'

// What the person answers to a prompt. A card shows why an answer failed, and stays for another try.

const codeOf = (error: unknown) => (error as { code?: string }).code

export interface Answer {
  message?: string
  answers?: Record<string, string[]>
  /** The answers hold something private: an error says nothing that the server said. */
  secret?: boolean
}

/** Undefined: it went out, or somebody was first. Otherwise why it did not. */
export async function answerPrompt(session: string, requestId: string, decision: Decision, { secret, ...more }: Answer = {}): Promise<string | undefined> {
  try {
    await inSession(session, 'answerSessionPrompt', { requestId, decision, ...more })
  } catch (error) {
    // Answered on another device: the prompt goes away by itself.
    if (codeOf(error) === 'prompt_not_open') return void notify('This was already answered.')
    if (secret) return "Couldn't send your answer. Try again."
    return error instanceof Error ? error.message : "Couldn't send your answer."
  }
}

/** Hands a secret to the agent's app request. The value goes to the server and nowhere else. */
export async function provideSecret(session: string, request: string, value: string): Promise<string | undefined> {
  const server = knownSession(session)?.server
  if (!server) return 'This session is no longer available.'
  try {
    await core(server).call('answerUiRequest', { request, answer: { value } })
  } catch (error) {
    if (codeOf(error) === 'prompt_not_open') return 'The agent no longer needs this secret.'
    return "Couldn't send the secret. Try again."
  }
}
