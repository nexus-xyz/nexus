import { useSessionRow } from '../sessions/lists'
import { bySession, kept } from '../kept'

// The Artifacts tab beside a session: which page it shows. Each session keeps its own, also after a restart, and going
// back to a session never opens the pane by itself (GPUI workspace/artifact_slots.rs).

export interface ArtifactView {
  /** What is open: `page:<id>` for a page, or the Library's key of something shared. None: the list. */
  open?: string
  /** The version the person went back to. None: the latest, also when a newer one comes. */
  version?: number
  /** The person edits it by hand. */
  editing?: boolean
  /** What was open before the list: its row is marked. */
  last?: string
  /** The list shows the whole Library, not only what this session made. */
  all?: boolean
}

const NONE: ArtifactView = {}
const useViews = kept<ArtifactView>('artifacts', { session: bySession })
export const artifactOf = (session: string): ArtifactView => useViews.getState()[session] ?? NONE
export const useArtifact = (session: string): ArtifactView => useViews((all) => all[session] ?? NONE)
const change = (session: string, next: ArtifactView) => useViews.put(session, { ...artifactOf(session), ...next })

export const pageKey = (id: string) => `page:${id}`

/** Shows an artifact at its latest version. The tab itself opens with `openTool`. */
export const showArtifact = (session: string, open: string) => change(session, { open, last: open, version: undefined, editing: undefined })
export const showVersion = (session: string, version: number | undefined) => change(session, { version })
export const showArtifacts = (session: string) => change(session, { open: undefined, version: undefined, editing: undefined })
export const editArtifact = (session: string, editing: boolean) => change(session, { editing: editing || undefined, version: undefined })
export const showWholeLibrary = (session: string, all: boolean) => change(session, { all })

/** The session on this device that has this artifact open, or had it last. */
export function useMakerOf(key: string): string | undefined {
  const session = useViews((all) => Object.keys(all).find((id) => all[id]?.open === key) ?? Object.keys(all).find((id) => all[id]?.last === key))
  const known = useSessionRow(session)
  return known && session
}
