import { DOCUMENT } from '@shared/documents'
import { useServerOf } from '@/models/sessions'
import { failed } from '@/models/notices'
import { useGit } from '@/models/workbench/changes'
import { call, platform } from '@/services/platform'

export interface Outside {
  reveal(path: string): void
  editor(path: string): void
  /** Absent for a file this computer only runs or reads as code. */
  open(path: string): (() => void) | undefined
}

/** What this computer can do with a file of the session, when the file is on it. */
export function useOpenOutside(session: string): Outside | undefined {
  const folder = useGit(session).data?.folder
  const local = useServerOf(session) === 'local'
  if (!local || !folder || !platform().has.revealInFolder) return undefined
  const at = (path: string) => ({ path: path.startsWith('/') ? path : `${folder}/${path}` })
  return {
    reveal: (path) => void call('app.showInFolder', at(path)).catch(failed("Couldn't show the file")),
    editor: (path) => void call('app.openInEditor', at(path)).catch(failed("Couldn't open the editor")),
    open: (path) => (DOCUMENT.test(path) ? () => void call('app.openFile', at(path)).catch(failed("Couldn't open the file")) : undefined),
  }
}
