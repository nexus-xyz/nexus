import { bySession, kept } from './kept'

// Where the person was in a session's views, so that they are there again: after going elsewhere and after a restart.
// Read once as a view opens and written as it scrolls. Nothing draws from it.

/** The row at the top of the view, and how far into it. */
export interface RowPlace {
  key: string
  offset: number
}

interface Places {
  /** Absent: at the end, where the transcript follows the agent. */
  transcript?: RowPlace
  changes?: RowPlace
  /** The path of the row at the top of the file tree. */
  tree?: string
  /** How far down each open file was. */
  files?: Record<string, number>
}

const places = kept<Places>('place', { session: bySession })
const waiting = new Map<string, Places>()
let timer: ReturnType<typeof setTimeout> | undefined

export const placeOf = (session: string): Places => ({ ...places.getState()[session], ...waiting.get(session) })

/** Written when the scrolling pauses. A value of undefined forgets that place. */
export function keepPlace(session: string, place: Places) {
  waiting.set(session, { ...waiting.get(session), ...place })
  clearTimeout(timer)
  timer = setTimeout(write, 400)
}
function write() {
  clearTimeout(timer)
  for (const [session, place] of waiting) places.put(session, { ...places.getState()[session], ...place })
  waiting.clear()
}
if (typeof window !== 'undefined') window.addEventListener('pagehide', write)

export const keepFilePlace = (session: string, path: string, top: number) => keepPlace(session, { files: { ...placeOf(session).files, [path]: Math.round(top) } })
