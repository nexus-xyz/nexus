import { useContext, useMemo } from 'react'
import type { Row } from '@/models/sessions'
import { agentFolder, Folder } from '../folder'
import { fold } from '../folds'
import { useOpened } from '../foldState'
import { AgentGroup } from './AgentGroup'
import { RowView } from './RowView'
import { StepsCard } from './StepsCard'

/**
 * What a sub-agent did, folded by the same rules as the transcript: a line that opens to its steps. Its paths are said
 * from the folder it works in; a sub-agent that never says one works where its parent does.
 */
export function AgentSteps({ rows, session }: { rows: readonly Row[]; session: string }) {
  const opened = useOpened(session)
  // Not busy: its row says that it works, and many that work side by side would push the answer away.
  const items = useMemo(() => fold(rows, opened, false), [rows, opened])
  const above = useContext(Folder)
  const own = useMemo(() => agentFolder(rows), [rows])
  return (
    <Folder value={own ?? above}>
      <div className="flex flex-col gap-0.5 pl-[38px]">
        {items.map((item) =>
          item.kind === 'row' ? <RowView key={item.key} row={item.row} session={session} /> : item.kind === 'agents' ? <AgentGroup key={item.key} rows={item.rows} session={session} /> : (
            // Its marks stand under the words of the sub-agent, where its text does.
            <div key={item.key} className="-ml-3">
              <StepsCard item={item} session={session} inner />
            </div>
          ),
        )}
      </div>
    </Folder>
  )
}
