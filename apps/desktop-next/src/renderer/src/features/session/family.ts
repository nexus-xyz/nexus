import { asksOf } from '@shared/view-models/attention'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'

// What works for a session: its sub-agents and its subsessions. Its side chats: models/beside.ts.

export function statusOf(row: SessionRow): { word: string; tone: 'waiting' | 'running' | 'failed' | 'quiet' } {
  if (asksOf(row) > 0) return { word: 'Needs input', tone: 'waiting' }
  if (row.busy) return { word: 'Working', tone: 'running' }
  if (row.limited) return { word: 'Usage limit', tone: 'waiting' }
  if (row.state === 'error') return { word: 'Error', tone: 'failed' }
  return { word: 'Done', tone: 'quiet' }
}
