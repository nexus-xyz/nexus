import { useContext, useState } from 'react'
import { openTool } from '@/models/pane'
import type { ToolRow } from '@/models/registry'
import { modelName } from '@/lib/format'
import { Button } from '@/ui'
import { agentState } from '../agentCard'
import { taskNode } from '../crewTree'
import { Stored } from '../stored'
import { AgentBody, AgentLine } from './AgentCard'
import { AgentMark, AgentStatus } from './AgentStatus'

const SHOWN = 4

/** Sub-agents at work side by side: the one line of each one's card, which opens to what it did. */
export function AgentGroup({ rows, session }: { rows: readonly ToolRow[]; session: string }) {
  const [open, setOpen] = useState<string>()
  const stored = useContext(Stored)
  return (
    <section aria-label={`${rows.length} sub-agents`} className="overflow-hidden rounded-control border border-border py-1">
      {(stored ? rows : rows.slice(0, SHOWN)).map((row) => {
        const node = { ...taskNode(row, session), state: agentState(row) }
        return (
          <div key={row.key}>
            <button type="button" aria-expanded={open === row.key} onClick={() => setOpen(open === row.key ? undefined : row.key)} className="focus-ring transition-state flex h-9 w-full items-center gap-2 px-3 text-left text-sm hover:bg-hover">
              <AgentMark node={node} />
              <span className="min-w-0 max-w-[45%] shrink-0 truncate text-foreground">{node.name}</span>
              <AgentStatus node={node} />
              <span className="shrink-0 text-xs text-faint @max-[560px]:hidden">{node.model ? modelName(node.model) : node.role}</span>
              <AgentLine row={row} className="flex-1 text-xs" />
            </button>
            {open === row.key && (
              <div className="px-3 pb-2">
                <AgentBody row={row} session={session} />
              </div>
            )}
          </div>
        )
      })}
      {rows.length > SHOWN && !stored && (
        <Button size="sm" variant="ghost" className="ml-1 text-muted-foreground" onClick={() => openTool(session, 'agents')}>
          +{rows.length - SHOWN} more · Open the Agents tab
        </Button>
      )}
    </section>
  )
}
