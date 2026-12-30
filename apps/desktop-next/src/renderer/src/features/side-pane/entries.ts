import { isIde, useIsIde } from '@/models/ide'
import { CLOSABLE } from '@/models/pane'
import { type Tool, tools } from '@/models/registry'
import { useHasMachine, useLive, useProject, useSessionRow } from '@/models/sessions'
import { offers } from '@/models/workbench/server'
import { isCommand, useTerminals } from '@/models/workbench/terminals'

// What the pane can open for a session: the list that its tabs, "+" and the menu beside the pane's button share (the desktop app
// side_pane/entries.rs).

/** The tools there are for a session: the ones always there, then the rest. */
export function useTools(session: string): readonly Tool[] {
  // Drawn again when the session gets a machine.
  useHasMachine(session)
  return inOrder(tools.use(), session, useIsIde(session))
}
/** The same, outside of a component. The shortcuts count in this order too. */
export const toolsOf = (session: string) => inOrder(tools.all(), session, isIde(session))

/** The IDE shows the files itself. */
function inOrder(every: readonly Tool[], session: string, ide: boolean): readonly Tool[] {
  const all = every.filter(({ id, when }) => when?.(session) !== false && !(ide && id === 'files'))
  return [...all.filter(({ id }) => !CLOSABLE.has(id)), ...all.filter(({ id }) => CLOSABLE.has(id))]
}

/** What a tool's row says under its name. */
export function useCaption(session: string): (tool: string) => string | undefined {
  const row = useSessionRow(session)
  const folder = useProject(row?.project)?.name
  return (tool) => {
    if (tool === 'browser') return 'Web pages and local servers'
    if (tool !== 'terminal') return undefined
    if (row?.where.kind !== 'local') return "Opens on the session's server"
    return folder ? `Opens in ${folder}` : 'Opens in your home folder'
  }
}

/** What a tab or row wears: how many sub-agents there are, and whether a command waits for the person or runs. */
export function useMarks(session: string): (tool: string) => { count?: number; busy?: boolean; waiting?: boolean } {
  // A count of a part of the session would be a wrong one.
  const agents = useLive(session, (live) => live.from > 0 ? 0 : live.rows.filter((row) => row.kind === 'tool' && (row.name === 'Task' || row.name === 'Agent')).length)
  const commands = useTerminals(session, { enabled: offers(session, 'terminals') })
  const busy = !!commands.data?.some((one) => isCommand(one) && one.state === 'running')
  const waiting = !!commands.data?.some((one) => one.state === 'awaitingUser')
  return (tool) => (tool === 'agents' ? { count: agents || undefined } : tool === 'commands' ? { busy, waiting } : {})
}
