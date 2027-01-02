import type { MentionTone } from '@/ui'

// Sessions on the person's other computers (`listSessionDirectory`). Apart from session.ts: only what loads later uses
// these, so that a session opens without them.

/** The colour of the dot of a session on another computer, from the status its own server gives. */
export function directoryTone(status: string | null | undefined): MentionTone {
  if (!status) return 'idle'
  if (/run|busy|work|start/i.test(status)) return 'working'
  if (/wait|input|ask|block|you/i.test(status)) return 'waiting'
  if (/fail|error/i.test(status)) return 'failed'
  return 'idle'
}

/** Where a session on another computer runs, in a word or two. */
export const directoryWhere = (kind: string) => (kind === 'cloud' ? 'Cloud' : 'Another computer')
