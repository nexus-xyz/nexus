import { navigate } from '@/models/navigation'
import { openTool } from '@/models/pane'
import { tools } from '@/models/registry'
import { pageKey, showArtifact } from '@/models/workbench/artifacts'

// A design, a deck or a board that the person opened starts over the whole session, as in the desktop app. Once for each
// page: leaving that stays left. What the agent opens by itself never does.
const byHand = new Set<string>()
const begun = new Set<string>()

/** The person opened it, in the pane that is there. */
export function openArtifact(session: string, key: string) {
  byHand.add(key)
  showArtifact(session, key)
}

/** Whether a page that turned out to be a canvas starts in full view now. */
export function startsFull(key: string): boolean {
  if (!byHand.has(key) || begun.has(key)) return false
  begun.add(key)
  return true
}

/** A page beside its session. Where there is no pane, such as in an old chat, it opens in the Library. */
export function openPage(session: string, id: string) {
  if (tools.get('artifacts')?.when?.(session) === false) return navigate('library', { open: id })
  openArtifact(session, pageKey(id))
  openTool(session, 'artifacts')
}
