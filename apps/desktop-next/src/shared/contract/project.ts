import type { ChangeStatus } from '../nexus-kit/protocol/types'

// The folder of a project on this computer before its first session. The core protocol gives the files of a
// session only, so the host reads the folder itself. Nothing here writes: that begins with the
// session, and so do terminals.

export interface ProjectPage {
  /** Base64. */
  content: string
  size: number
  /** Another one when the file changed. */
  version: string
  next: number | null
}
export interface ProjectApi {
  'project.folder': { params: { project: string }; result: string }
  'project.files': { params: { project: string }; result: { files: string[]; more: boolean } }
  'project.changes': { params: { project: string }; result: { path: string; status: ChangeStatus }[] }
  'project.read': { params: { project: string; path: string; from: number }; result: ProjectPage }
}
