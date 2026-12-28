import type { Operations, OperationName } from '@shared/nexus-kit/protocol/types'
import { call } from '@/services/platform'
import { CUT, projectOfPlace } from './place'

// A project's folder before its first session, asked for with the words of a session's folder: the same views show both.
// The core protocol has no word for it, so the host answers (src/shared/contract/project.ts). It is read only.

type Answers = { [Name in OperationName]?: (project: string, args: Omit<Operations[Name]['args'], 'session'>) => Promise<Partial<Operations[Name]['answer']>> }
const answers: Answers = {
  getSessionGit: async (project) => ({ folder: await call('project.folder', { project }) }),
  listSessionFiles: async (project) => {
    const { files, more } = await call('project.files', { project })
    // The engine names no more than it read, and there is no second page.
    return { entries: files.map((path) => ({ path, name: path.slice(path.lastIndexOf('/') + 1), kind: 'file' })), next: more ? CUT : null }
  },
  getSessionChanges: async (project) => ({ files: (await call('project.changes', { project })).map((file) => ({ ...file, added: 0, removed: 0 })) }),
  readSessionFile: async (project, { path, offset }) => {
    const { content, size, version, next } = await call('project.read', { project, path, from: offset ?? 0 })
    return { content, encoding: 'base64', size, sha256: version, nextOffset: next }
  },
}

export async function inProject<Name extends OperationName>(place: string, name: Name, args: Omit<Operations[Name]['args'], 'session' | 'idempotencyKey'>): Promise<Operations[Name]['answer']> {
  const answer = answers[name]
  if (!answer) throw new Error("Available after the project's first session.")
  return (await answer(projectOfPlace(place), args as never)) as Operations[Name]['answer']
}
