import { useMemo } from 'react'
import type { Row } from '@/models/sessions'
import { fold } from '../folds'
import { useOpened } from '../foldState'
import { AgentGroup } from './AgentGroup'
import { FoldRow } from './FoldRow'
import { RowView } from './RowView'
import { Depth } from './Transcript'

/**
 * What a sub-agent did, folded by the same rules as the transcript: its reads, searches and commands become one line
 * ("Explored 12 files, ran 3 commands") that opens to them. Its edits and its own sub-agents stay in view.
 */
export function AgentSteps({ rows, session }: { rows: readonly Row[]; session: string }) {
  const { open, all } = useOpened(session)
  // Not busy: the transcript's last line names the step that runs, and a sub-agent has no such line, so it stays in its card.
  const items = useMemo(() => fold(rows, open, all, false), [rows, open, all])
  return (
    <div className="flex flex-col gap-0.5 pl-5">
      {items.map((item) => (
        <Depth key={item.key} depth={item.depth}>
          {item.kind === 'row' ? <RowView row={item.row} session={session} /> : item.kind === 'agents' ? <AgentGroup rows={item.rows} session={session} /> : <FoldRow session={session} item={item} />}
        </Depth>
      ))}
    </div>
  )
}
