import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { plainError } from '@/lib/errorWords'
import { agentName } from '@/lib/format'
import type { CoreServerName } from '@/services/core'
import { unanswered } from '@/services/unanswered'
import { scopedStore } from '../scope'

/** Why New session cannot start what its box holds. It stays said until the person changes something. */
export const useRefused = scopedStore<{ refused?: Error }>(() => ({}), { early: true })

/** The project has nothing that a cloud machine could work on. Asking again never helps. */
export const noRepository = (error: Error) => error instanceof CallError && error.error?.nexus?.reason === 'project_has_no_repos'

/** Why a start on `server` failed, in words that say what to do. */
export function startWords(error: Error, server: CoreServerName): string {
  if (error instanceof CallError && error.kind === 'notConnected')
    return server === 'local' ? 'Nexus is still starting on this computer. Send your message again in a moment.' : "Nexus isn't connected to the cloud. Check your connection, then send again."
  if (server === 'nexus') return unanswered(error) ? 'No reply yet. Nexus may have your message: check your session list.' : error.message
  if (unanswered(error)) return "No reply yet, so the session may have started. Check your session list. Sending the same message again won't start a second one."
  const about = error instanceof CallError ? error.error?.nexus : undefined
  if (about?.reason === 'agent_model_mismatch') return typeof about.modelAgent === 'string' ? `This model runs on ${agentName(about.modelAgent)}. Pick ${agentName(about.modelAgent)}, or another model.` : "This agent can't run this model. Pick another agent or model."
  if (noRepository(error)) return 'This project has no repository yet. A cloud session needs one.'
  return plainError(error.message).words
}
