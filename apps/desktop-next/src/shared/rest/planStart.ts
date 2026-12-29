import { GatewayError } from '../gateway'
import { refusalOf, SESSION_STOPPED } from '../planLogins'
import { defineRest } from './api'
import { obj, str } from './read'

// A cloud session that the person's own plan pays for. The core protocol starts sessions on Nexus credits only
//, so this start goes over REST.

export interface PlanStart {
  /** Empty: a session with no project. */
  project: string
  agent: string
  /** Which of the person's logins on the server (`pln_…`). Undefined: this computer gives the machine its plan. */
  login?: string
  model?: string
  effort?: string
  mode?: string
  text: string
  /** The ids that `uploadAttachment` answered with no session. Only to a server with `planAttachments`. */
  attachments?: string[]
  /** The same start again is one session. */
  key: string
}

export interface PlanStarted {
  session: string
  /** The server had this start already, as another one, and this is the session it made. */
  before?: true
}
/** The server holds the key for another start. */
export const OTHER_START = 'plan_login_other_start'
/** The same, and it says that no session came of that one. */
export const NONE_STARTED = 'plan_login_none_started'

declare module './api' {
  interface RestApi {
    'planStart.run': { params: PlanStart; result: PlanStarted }
  }
}

export default defineRest<'planStart'>({
  'planStart.run': async ({ project, agent, login, model, effort, mode, text, attachments, key }, rest) => {
    let before: string | null | undefined
    const files = attachments?.length ? { attachments } : {}
    const answer = await rest.post('/v1/sessions', { projectId: project || undefined, agent, model, effort, permissionMode: mode, prompt: text, idempotencyKey: key, payer: 'plan', planAccount: login, ...files }).catch((error: unknown) => {
      if (error instanceof GatewayError && error.code === OTHER_START) {
        // Only the person's own sign-in reads it. Left out: nobody can say whether there is a session.
        before = obj(obj(obj(error.body).error).nexus).sessionId as string | null | undefined
        if (before === null) throw new GatewayError(error.message, error.status, NONE_STARTED, error.body)
        if (str(before)) return { id: before }
      }
      const why = error instanceof GatewayError && error.code === SESSION_STOPPED ? 'You stopped the cloud sessions on your plans while this one was starting. Send your message again to start a new one.' : refusalOf(error, agent)
      // The rest of it says whether the same start may be sent again.
      throw why && error instanceof GatewayError ? new GatewayError(why, error.status, error.code, error.body) : error
    })
    const session = str(obj(answer).id)
    if (!session) throw new Error("Couldn't open the new session. Look for it in the sidebar.")
    return { session, ...(before && { before: true as const }) }
  },
})
