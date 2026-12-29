import { PanelRight } from 'lucide-react'
import { keyCaps } from '@/models/keys'
import { openTool, useOpenTool } from '@/models/pane'
import { commands } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { togglePaneToNews, useFollow } from '@/models/workbench/follow'
import { ContextMenu, ContextMenuItem, IconButton } from '@/ui'
import { Dot } from './Dot'
import { useMarks, useTools } from './entries'

/** Opens the pane, on the tool it had. A right click offers each tool: the same as the pane's tabs. While the pane is open its
 * own bar closes it, so the session's bar leaves the room to the title. */
export function PaneButton({ session }: { session: string }) {
  const open = useOpenTool(session)
  const started = useSessionRow(session) !== undefined
  const offered = useTools(session)
  if (!offered[0] || open) return null
  return (
    <span className="relative flex items-center">
      <ContextMenu content={<Tools session={session} />}>
        <IconButton data-keeps-drawer icon={PanelRight} label="Show the side pane" shortcut={keyCaps('Mod+Alt+\\')} onClick={() => togglePaneToNews(session, offered[0]!.id)} />
      </ContextMenu>
      {started && <News session={session} />}
    </span>
  )
}

/** One dot for all the tools of a closed pane, the one that matters most. */
function News({ session }: { session: string }) {
  const offered = useTools(session)
  const dots = useFollow((s) => s.dots[session])
  const mark = useMarks(session)
  const waiting = offered.some(({ id }) => mark(id).waiting)
  // What only runs is not news: its row in the menu says it.
  if (!waiting && !offered.some(({ id }) => dots?.[id])) return null
  return <Dot waiting={waiting} className="pointer-events-none absolute top-1 right-1 z-1" />
}

function Tools({ session }: { session: string }) {
  const offered = useTools(session)
  const dots = useFollow((s) => s.dots[session])
  const mark = useMarks(session)
  return offered.map(({ id, label, icon }, at) => {
    const keys = commands.get(`pane.tool${at + 1}`)?.keys
    const { count, busy, waiting } = mark(id)
    return (
      <ContextMenuItem key={id} icon={icon} keys={keys ? keyCaps(keys) : undefined} onSelect={() => openTool(session, id)}>
        <span className="flex items-center gap-2">
          {label}
          {count !== undefined && <span className="text-xs text-muted-foreground">{count}</span>}
          {(dots?.[id] || busy || waiting) && <Dot busy={busy} waiting={waiting} />}
        </span>
      </ContextMenuItem>
    )
  })
}
