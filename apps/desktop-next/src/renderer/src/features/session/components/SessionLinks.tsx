import { type ReactNode, useMemo } from 'react'
import { openPage } from '@/features/artifacts'
import { openAddress } from '@/features/browser'
import { openTool } from '@/models/pane'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { sayError } from '@/models/workbench/server'
import { runSaved } from '@/models/workbench/commands'
import { notify } from '@/models/notices'
import { platform } from '@/services/platform'
import { type LinkHost, Links } from '@/ui/Markdown'
import { CommandRunner } from '@/ui/CodeBlock'

/** Where the links and the commands of a session's answers go. */
export function SessionLinks({ session, children }: { session: string; children: ReactNode }) {
  const here = useServerOf(session) === 'local'
  const code = useSessionRow(session)?.kind === 'code'
  const links = useMemo<LinkHost>(
    () => ({
      page: (id) => openPage(session, id),
      browser: !platform().has.desktop ? undefined : here ? (address) => (openTool(session, 'browser'), void openAddress(session, address, true)) : 'Preview is local to this computer',
    }),
    [session, here],
  )
  const run = useMemo(
    () =>
      code
        ? (command: string) =>
            // It runs in a terminal of the person's own, so that is what opens: Commands lists the agent's.
            void runSaved(session, { command, name: command }).catch((error) => notify("Couldn't run the command", { description: sayError(error), tone: 'error' }))
        : null,
    [session, code],
  )
  return (
    <Links value={links}>
      <CommandRunner value={run}>{children}</CommandRunner>
    </Links>
  )
}
