import type { ProjectApi } from '@shared/contract'
import { GatewayError } from '@shared/gateway'
import { readMachines } from '@shared/rest/cloud'
import { carryTrust, dialGateway } from '../cloudTrust'
import { folderOf } from '../code/place'
import type { HostContext } from '../context'
import { changesIn, readPage } from '../project/files'
import type { Handlers } from './types'

const folder = (project: string, { code }: HostContext) => folderOf(code.engine, `project:${project}`)

export const projectHandlers: Handlers<keyof ProjectApi> = {
  'project.folder': ({ project }, context) => folder(project, context),
  'project.files': async ({ project }, { local }) => {
    const { files, truncated } = await local.v1<{ files: string[]; truncated?: boolean }>('wb_files', { projectId: project })
    return { files, more: !!truncated }
  },
  'project.changes': async ({ project }, context) => changesIn(await folder(project, context)),
  'project.read': async ({ project, path, from }, context) => readPage(await folder(project, context), path, from),
  'project.carryTrust': async ({ sessions }, { auth }) => {
    const gateway = auth.gateway
    const machines = await gateway.get('/v1/cloud/machines').then(readMachines, (error: unknown) => {
      // Cloud machines are off, or not for this person: there is no cloud copy to trust.
      if (error instanceof GatewayError && [403, 404, 405].includes(error.status)) return null
      throw error
    })
    if (!machines) return Object.fromEntries(sessions.map((session) => [session, 'settled' as const]))
    return carryTrust(sessions, machines, dialGateway(gateway))
  },
}
