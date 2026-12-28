import { kept } from '../kept'

// Text the person typed into a file and did not save. This device keeps it (../kept.ts), so that a reload, a crash or
// a quit does not lose it.

export interface Draft {
  text: string
  /** What the person started from. */
  base: string
  baseSha256: string
}

const sessionOf = (id: string) => id.split('\n', 1)[0]!
const files = kept<Draft>('file', { words: true, session: sessionOf })

export const keepFileDraft = (session: string, path: string, draft: Draft | undefined) => files.put(`${session}\n${path}`, draft)

/** What was kept for a session's files, by path. */
export const keptDrafts = (session: string): Record<string, Draft> =>
  Object.fromEntries(Object.entries(files.getState()).flatMap(([id, draft]) => (draft && sessionOf(id) === session ? [[id.slice(session.length + 1), draft]] : [])))
