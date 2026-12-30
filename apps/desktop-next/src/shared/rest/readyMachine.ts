import { defineRest } from './api'

// The machine of the next cloud session starts while the person types its first message.

export interface ReadyMachine {
  /** Undefined: a session with no project. */
  project?: string
  /** It will run on the person's own plan. */
  onPlan: boolean
  /** The key that the session is started with. */
  key: string
}
/** The start with this key came too late for its machine, or asks for another one. Nothing was started. */
export const MACHINE_GONE = 'prepared_machine_gone'

declare module './api' {
  interface RestApi {
    'readyMachine.make': { params: ReadyMachine; result: void }
  }
}

export default defineRest<'readyMachine'>({
  'readyMachine.make': async ({ project, onPlan, key }, rest) => void (await rest.post('/v1/cloud/prepared-machines', { projectId: project, onPlan, idempotencyKey: key })),
})
