import { type ReactNode, useCallback } from 'react'
import { failed, notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { part } from '@/models/registry'
import { useServerOf } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { findFile, openFile } from '@/models/workbench/files'
import { call, platform } from '@/services/platform'
import type { FileLink } from '@/lib/fileLinks'
import { FileOpener, FilePeek } from '@/ui/Markdown'

const Peek = part<{ session: string; path: string; line?: number }>(() => import('./Peek').then((m) => m.Peek))

/** The path inside the session's folder, when the answer wrote it whole. */
const within = (folder: string | null | undefined, path: string) => (folder && path.startsWith(`${folder}/`) ? path.slice(folder.length + 1) : path)

/** Around a session's answers: a file they name opens in Files at its line, or with Mod in the person's editor. */
export function FileLinks({ session, children }: { session: string; children: ReactNode }) {
  const folder = useGit(session).data?.folder
  const local = useServerOf(session) === 'local'
  const open = useCallback(
    async ({ path, line }: FileLink, outside: boolean) => {
      const found = await findFile(session, within(folder, path))
      if (outside && local && folder && platform().has.revealInFolder) {
        if (!found.startsWith('/')) return void call('app.openInEditor', { path: `${folder}/${found}` }).catch(failed("Couldn't open the editor"))
        return void notify('Only files of this session open in the editor.')
      }
      openFile(session, found, { line })
      openTool(session, 'files')
    },
    [session, folder, local],
  )
  const peek = useCallback(
    ({ path, line }: FileLink) => (
      <Peek session={session} path={within(folder, path)} line={line} />
    ),
    [session, folder],
  )
  return (
    <FileOpener value={open}>
      <FilePeek value={peek}>{children}</FilePeek>
    </FileOpener>
  )
}
