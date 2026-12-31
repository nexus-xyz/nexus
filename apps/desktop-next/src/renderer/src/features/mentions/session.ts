import { attentionOf, type Mark, markOf, stateWords } from '@shared/view-models'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { MentionTone } from '@/ui'

/** The colour of a named session's dot: the hue of its sidebar mark. */
export const toneOf = (mark: Mark): MentionTone => (mark === 'running' || mark === 'background' || mark === 'backgroundUnread' ? 'working' : mark === 'you' ? 'waiting' : mark === 'failed' ? 'failed' : 'idle')

/** How a session stands, as its sidebar row says it. `seenAt`: when the person last looked at it. */
export function standing(row: SessionRow, seenAt: number | undefined) {
  const attention = attentionOf(row, seenAt)
  const mark = markOf(row, attention)
  return { mark, tone: toneOf(mark), state: stateWords(row, attention, mark) }
}
