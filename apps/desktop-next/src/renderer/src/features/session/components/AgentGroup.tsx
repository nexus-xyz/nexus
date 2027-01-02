import { useContext, useState } from 'react'
import { openTool } from '@/models/pane'
import type { ToolRow } from '@/models/registry'
import { modelName } from '@/lib/format'
import { Button, Collapse, Grows, type Run } from '@/ui'
import { agentState } from '../agentCard'
import { type AgentNode, taskNode } from '../crewTree'
import { Stored } from '../stored'
import { AgentBody, AgentLine } from './AgentCard'
import { AgentStatus } from './AgentStatus'
import { CallPicture } from './CallLogo'
import { CardRow, UNDER } from './StepRow'
import { SURFACE } from './StepsCard'

const SHOWN = 4
const RUNS: Record<AgentNode['state'], Run> = { running: 'running', needs: 'waiting', failed: 'bad', completed: 'done', stopped: 'over' }

/** Sub-agents at work side by side: the one line of each one's card, which opens to what it did. */
export function AgentGroup({ rows, session }: { rows: readonly ToolRow[]; session: string }) {
  const [open, setOpen] = useState<string>()
  const stored = useContext(Stored)
  return (
    <Grows of={Math.min(rows.length, SHOWN + 1)} className={SURFACE}>
      <section aria-label={`${rows.length} sub-agents`} className="p-1">
        {(stored ? rows : rows.slice(0, SHOWN)).map((row) => {
          const node = { ...taskNode(row, session), state: agentState(row) }
          return (
            <div key={row.key} className="animate-fade">
              <CardRow picture={<CallPicture of="agent" />} open={open === row.key} onPress={() => setOpen(open === row.key ? undefined : row.key)} run={RUNS[node.state]} waits={node.state === 'needs'}>
                <span className="min-w-0 max-w-[45%] shrink-0 truncate text-foreground">{node.name}</span>
                <AgentStatus node={node} />
                <span className="shrink-0 text-xs text-faint @max-[560px]:hidden">{node.model ? modelName(node.model) : node.role}</span>
                <AgentLine row={row} className="flex-1 text-xs" />
              </CardRow>
              <Collapse open={open === row.key} className={`${UNDER} pb-2`}>
                <AgentBody row={row} session={session} />
              </Collapse>
            </div>
          )
        })}
        {rows.length > SHOWN && !stored && (
          <Button size="sm" variant="ghost" className="ml-1 text-muted-foreground" onClick={() => openTool(session, 'agents')}>
            +{rows.length - SHOWN} more · Open the Agents tab
          </Button>
        )}
      </section>
    </Grows>
  )
}
