import type { SessionRequestAnswer } from '@shared/nexus-kit/protocol/types'
import { inSession } from '../change'

// What the person answers to a request of the agent, and takes back of what it did. The lists change by what the
// server sends.

/** Undefined: it went out. Otherwise why it did not. */
export async function answerRequest(session: string, request: string, answer: SessionRequestAnswer): Promise<string | undefined> {
  return inSession(session, 'answerSessionRequest', { request, answer }).then(
    () => undefined,
    // Answered on another device: the card goes by itself.
    (error: Error & { code?: string }) => (error.code === 'prompt_not_open' ? 'This was already answered.' : error.message || "Couldn't send your answer."),
  )
}

export async function undoAction(session: string, run: string): Promise<string | undefined> {
  return inSession(session, 'undoSessionAction', { run }).then(
    () => undefined,
    (error: Error) => error.message || "Couldn't undo it.",
  )
}
