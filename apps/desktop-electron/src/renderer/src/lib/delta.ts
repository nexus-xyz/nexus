import type { Delta } from './types'

/**
 * Applies a streaming delta to the open draft (docs/HOST-PROTOCOL.md section 9.10). Returns the new draft text,
 * or `null` when the delta removes the draft. Offsets count UTF-16 units, as JavaScript strings do.
 */
export function applyDelta(draft: string | undefined, delta: Pick<Delta, 'text' | 'offset'>): string | null {
  const hasOffset = typeof delta.offset === 'number'
  if (!hasOffset) return delta.text === '' ? null : delta.text
  if (delta.text === '') return draft ?? ''
  return (draft ?? '').slice(0, delta.offset) + delta.text
}
