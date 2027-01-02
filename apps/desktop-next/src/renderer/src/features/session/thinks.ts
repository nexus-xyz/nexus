import { useEffect, useState } from 'react'
import { STEP } from '@shared/nexus-agent/words'
import { hiddenTool } from '@shared/nexus-kit/protocol/steps'
import { type LiveSession, type Row, useLive, useSessionRow, useStopping } from '@/models/sessions'

// The moment before a step: the agent thinks of what to do next, and no row says it yet. The card of its steps says it
// then, in the place where the next step comes.

/** The state in a word, when it is more than that the agent works: what it works on says that better. */
export const lost = (status: { label: string } | undefined) => (status?.label === 'Working' ? undefined : status?.label)

const asked = (row: Row | undefined) => row?.kind === 'user' || row?.kind === 'inbox'

/** Nothing on the screen says what the agent does now. */
export function isAhead({ rows, turn, prompts, status }: Pick<LiveSession, 'rows' | 'turn' | 'prompts' | 'status'>): boolean {
  if (!turn || prompts.length > 0 || lost(status)) return false
  const last = rows.at(-1)
  // A thought that is over still says "Thinking" until the next thing comes.
  if (last?.kind === 'thinking') return false
  if (last?.kind === 'text') return !last.streaming
  if (last?.kind === 'nexus') return last.card.type !== 'seen' || last.card.now === undefined
  if (last?.kind !== 'tool') return true
  if (last.name === STEP) return last.state !== 'running'
  return last.state === 'done' || last.state === 'failed' || last.state === 'denied' || (last.state === 'running' && hiddenTool(last.name) && last.name !== 'AskUserQuestion')
}

/** Shorter than this it is not said, in ms: quick calls follow each other at once, and a turn ends right after its answer. */
const SOON = 300
/** After words it is most often the end of the turn, which takes a moment to come, in ms. */
const AFTER_WORDS = 1_200

/** `isAhead` for long enough to say so. After a message it is at once: nothing else says that it was heard. */
export function useAhead(session: string, on: boolean): boolean {
  const heard = useLive(session, ({ rows }) => on && asked(rows.at(-1)))
  const wait = useLive(session, ({ rows }) => (rows.at(-1)?.kind === 'text' ? AFTER_WORDS : SOON))
  const now = useIsAhead(session, on)
  const [late, setLate] = useState(false)
  if (!now && late) setLate(false)
  useEffect(() => {
    if (!now) return
    const timer = setTimeout(() => setLate(true), wait)
    return () => clearTimeout(timer)
  }, [now, wait])
  return now && (heard || late)
}

export function useIsAhead(session: string, on = true): boolean {
  const requests = (useSessionRow(session)?.details?.openRequests ?? 0) > 0
  const startedAt = useLive(session, (s) => s.turn?.startedAt)
  const stopping = useStopping((s) => startedAt !== undefined && s[session] === startedAt)
  return useLive(session, (s) => on && isAhead(s)) && !requests && !stopping
}
