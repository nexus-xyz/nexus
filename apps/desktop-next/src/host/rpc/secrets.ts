import type { SecretsApi } from '@shared/contract'
import { machineOf } from '@shared/planMachine'
import type { HostContext } from '../context'
import { machineSocket } from '../plans/machine'
import { activeSecrets, type Line, revokeSecrets } from '../secrets'
import type { Handlers } from './types'

/** To the engine that has the session's secret files. Undefined: its cloud machine is not up, so nothing is asked. */
async function lineTo(session: string, cloud: boolean, { auth, local }: HostContext): Promise<Line | undefined> {
  if (!cloud) return local.v1Line()
  const safe = auth.gateway.forSecret()
  const machine = safe && (await machineOf(safe, session))
  if (!safe || !machine?.online || machine.barred) return undefined
  // Gateway knows the person already, so the machine asks for no token of its own.
  return { socket: machineSocket(safe, machine.id), token: '' }
}

export const secretsHandlers: Handlers<keyof SecretsApi> = {
  // A cloud machine is one session's, with its subagents: all that it holds is the session's.
  'secrets.active': async ({ session, cloud, seen }, context) => {
    const line = await lineTo(session, cloud, context)
    return line ? activeSecrets(line, cloud ? undefined : session, seen) : { secrets: [] }
  },
  'secrets.revoke': async ({ session, cloud, secrets }, context) => {
    const line = await lineTo(session, cloud, context)
    if (!line) throw new Error('The cloud machine is not connected.')
    await revokeSecrets(line, secrets)
  },
}
