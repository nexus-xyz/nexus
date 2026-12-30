import { useContext, useMemo } from 'react'
import type { Row } from '@/models/sessions'
import { agentFolder, Folder } from '../folder'
import { fold } from '../folds'
import { useOpened } from '../foldState'
import { AgentGroup } from './AgentGroup'
import { FoldRow } from './FoldRow'
import { RowView } from './RowView'
import { Depth } from './Transcript'

/**
 * What a sub-agent did, folded by the same rules as the transcript: its reads, searches and commands become one line
 * ("Explored 12 files, ran 3 commands") that opens to them. Its edits and its own sub-agents stay in view. Its paths are
 * said from the folder it works in; a sub-agent that never says one works where its parent does.
 */
export function AgentSteps({ rows, session }: { rows: readonly Row[]; session: string }) {
  const { open, all } = useOpened(session)
  // Not busy: the transcript's last line names the step that runs, and a sub-agent has no such line, so it stays in its card.
  const items = useMemo(() => fold(rows, open, all, false), [rows, open, all])
  const above = useContext(Folder)
  const own = useMemo(() => agentFolder(rows), [rows])
  return (
    <Folder value={own ?? above}>
      <div className="flex flex-col gap-0.5 pl-5">
        {items.map((item) => (
          <Depth key={item.key} depth={item.depth}>
            {item.kind === 'row' ? <RowView row={item.row} session={session} /> : item.kind === 'agents' ? <AgentGroup rows={item.rows} session={session} /> : <FoldRow session={session} item={item} />}
          </Depth>
        ))}
      </div>
    </Folder>
  )
}
