import { useContext, useState } from 'react'
import { openTool } from '@/models/pane'
import type { ToolRow } from '@/models/registry'
import { modelName } from '@/lib/format'
import { Button, type Run } from '@/ui'
import { type AgentNode, stepLine, taskNode } from '../crewTree'
import { Stored } from '../stored'
import { AgentStatus } from './AgentStatus'
import { CallPicture } from './CallLogo'
import { CardRow } from './StepRow'
import { ToolCall } from './ToolCall'

const SHOWN = 4
const RUNS: Record<AgentNode['state'], Run> = { running: 'running', needs: 'waiting', failed: 'bad', completed: 'done', stopped: 'over' }

/** Sub-agents at work side by side: a line for each, which opens to what it did. */
export function AgentGroup({ rows, session }: { rows: readonly ToolRow[]; session: string }) {
  const [open, setOpen] = useState<string>()
  const stored = useContext(Stored)
  return (
    <section aria-label={`${rows.length} sub-agents`} className="rounded-lg bg-well p-1 shadow-panel">
      {(stored ? rows : rows.slice(0, SHOWN)).map((row) => {
        const node = taskNode(row, session)
        const now = row.children.findLast((child) => child.kind === 'tool')
        return (
          <div key={row.key}>
            <CardRow picture={<CallPicture of="agent" />} open={open === row.key} onPress={() => setOpen(open === row.key ? undefined : row.key)} run={RUNS[node.state]} waits={node.state === 'needs'}>
              <span className="min-w-0 max-w-[45%] shrink-0 truncate text-foreground">{node.name}</span>
              <AgentStatus node={node} />
              <span className="shrink-0 text-xs text-faint @max-[560px]:hidden">{node.model ? modelName(node.model) : node.role}</span>
              <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{now?.kind === 'tool' && stepLine(now)}</span>
            </CardRow>
            {open === row.key && (
              <div className="pb-1 pl-[26px]">
                <ToolCall row={row} session={session} />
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
