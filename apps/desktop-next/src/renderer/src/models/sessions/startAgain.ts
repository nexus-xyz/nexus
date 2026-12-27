import { kept } from '../kept'
import { createOnPlan, createSession } from './create'
import { cloudStart, keepStart, type StartArgs } from './cloudStarts'
import type { Sent } from './earlyStop'
import { post, unsentOf } from './outbox'

// A failed cloud session, started again as a new one. Its key comes from the old session, so two presses, two windows
// or two devices make one. The first message goes with the start and its files, and each one after it goes by itself,
// in its order, with a key from the old message.

export interface Again {
  /** The session that did not start. */
  of: string
  start: StartArgs
  /** What was sent after the first message. */
  rest: readonly { key: string; text: string }[]
  at: number
}

/** All that the person sent to a session that never began. */
export function againOf(session: string): Again | undefined {
  const one = cloudStart(session)
  if (!one) return undefined
  const rest = [...(one.waiting ?? []).map(({ turn, text }) => ({ key: turn, text })), ...unsentOf(session).map(([id, { text }]) => ({ key: id, text }))]
  return { of: session, start: one.start, rest: rest.map(({ key, text }) => ({ key: `again:${key}`, text })), at: Date.now() }
}

export const joined = (texts: readonly string[]) => texts.map((text) => text.trim()).filter(Boolean).join('\n\n')
/** The same as one message, for a message box. */
export const wordsOf = ({ start, rest }: Again) => joined([start.args.text, ...rest.map(({ text }) => text)])

/** One that got no answer: it may have started. New session has its words, and the same ones sent from there are it. */
const useAgain = kept<Again>('again', { words: true })
export const keepAgain = (again: Again | undefined) => useAgain.put('home', again)
/** Later than this, the same words are a new wish, as for any start (../change.ts). */
const SAME = 60 * 60_000
/** The start that `words` with these choices is, when nobody answered it. Another payer or other files make it a new one. */
export function repeats(words: string, own: StartArgs): Again | undefined {
  const again = useAgain.getState().home
  if (!again || Date.now() - again.at > SAME || wordsOf(again) !== words.trim() || again.start.args.project !== own.args.project) return undefined
  const { start } = again
  if (start.by === 'plan') return own.by === 'plan' && start.args.login === own.args.login ? again : undefined
  if (own.by === 'plan' || start.args.provider !== own.args.provider) return undefined
  return JSON.stringify(start.args.attachments ?? []) === JSON.stringify(own.args.attachments ?? []) ? again : undefined
}

/** Starts it, and sends the rest. Answers the new session. */
export async function startOnceMore({ of, start, rest }: Again, tell?: (sent: Sent) => void, made?: (session: string) => void): Promise<string> {
  const key = `again:${of}`
  const first = (session: string) => (keepStart(session, start), made?.(session))
  const next = await (start.by === 'plan' ? createOnPlan(start.args, key, tell, first) : createSession('cloud', start.args, key, tell, first, start.notes)).catch((error: Error & { code?: string }) => {
    // Another device was first, and what it sent is not the same.
    if (error.code === 'idempotency_key_reused') throw Object.assign(new Error("This session was already started again with a different message. Look for it in the sidebar. This message wasn't sent."), { status: 409 })
    throw error
  })
  for (const { key, text } of rest) void post(next, text, { key })
  return next
}
