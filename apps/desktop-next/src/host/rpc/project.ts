import type { ProjectApi } from '@shared/contract'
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
}
