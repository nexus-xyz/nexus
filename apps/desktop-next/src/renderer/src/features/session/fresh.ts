import { startInCloud, useChosen } from '@/features/home'
import { addToDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { knownSession } from '@/models/sessions'

/** A new session in the same place, with the same agent and model. `text`: what to have in its box. */
export function startFresh(session: string, text?: string) {
  const row = knownSession(session)?.row
  if (!row) return navigate('home')
  const { agent, model, effort, mode } = row
  useChosen.setState({ ...(agent && { agent }), ...(model && { model }), ...(effort && { effort }), ...(mode && { mode }), of: row.project ?? undefined }, true)
  if (!row.project && row.where.kind === 'cloud') startInCloud()
  if (text) addToDraft('home', text)
  navigate('home', { project: row.project ?? undefined })
}
