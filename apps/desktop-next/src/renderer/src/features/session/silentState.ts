import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { statusOf } from '@/models/workbench/commands'
import { isOpen } from '@/models/workbench/terminals'
import { age } from '@/lib/format'

/** How a silent command is doing now, in the words of the Commands list. */
export interface SilentNow {
  word: string
  /** It still runs: the person can stop it, and the waiting mark stays. */
  live: boolean
  stopping: boolean
  failed: boolean
}

/** What the right end of a silent command's row says. Undefined once the session's list no longer has it. */
export function silentNow(terminal: Terminal | undefined, now: number): SilentNow | undefined {
  if (!terminal) return undefined
  const status = statusOf(terminal)
  const stopping = !!terminal.stopping && isOpen(terminal)
  const live = isOpen(terminal) && !stopping
  const since = age(Date.parse(terminal.createdAt), now)
  const word = stopping ? 'Stopping…' : terminal.state === 'running' && since !== 'now' ? `${status.word} ${since}` : status.word
  return { word, live, stopping, failed: status.tone === 'danger' }
}
