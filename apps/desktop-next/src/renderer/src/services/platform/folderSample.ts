import type { FolderSettings, MemorySharing } from '@shared/contract/local'

// What the fake's folders answer in a browser. Only the first project's settings would turn something on.

const folders = new Map<string, FolderSettings>()
const folder = (project: string) => {
  const found: FolderSettings = folders.get(project) ?? { trusted: null, turnsOn: project === 'pr_app' ? { claude: '3 hooks, 2 pre-approved commands, 1 MCP server' } : {}, memory: 'shared' }
  folders.set(project, found)
  return found
}

export const readSample = (project: string) => ({ ...folder(project) })
export const trustSample = (project: string, trusted: boolean) => void (folder(project).trusted = trusted)
export const shareSample = (project: string, memory: MemorySharing) => void (folder(project).memory = memory)
