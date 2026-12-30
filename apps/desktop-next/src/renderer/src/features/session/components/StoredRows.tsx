import { useMemo } from 'react'
import type { Row } from '@/models/sessions'
import { duration } from '@/lib/format'
import { fold } from '../folds'
import { useOpened } from '../foldState'
import { Stored } from '../stored'
import { AgentGroup } from './AgentGroup'
import { FoldRow } from './FoldRow'
import { Said, RowView } from './RowView'
import { SentFiles } from './SentFiles'
import { Depth, gapBefore } from './Transcript'

/** The rows of a stored log as a session draws them, to read and to open, in another view. Nothing in them writes to the session. */
export function StoredRows({ rows, session, busy }: { rows: readonly Row[]; session: string; busy: boolean }) {
  const { open, all } = useOpened(session)
  const items = useMemo(() => fold(rows, open, all, busy), [rows, open, all, busy])
  return (
    <Stored.Provider value>
      {items.map((item, at) => (
        <div key={item.key} style={{ paddingTop: gapBefore(items[at - 1], item) }}>
          <Depth depth={item.depth}>{item.kind === 'row' ? <One row={item.row} session={session} /> : item.kind === 'agents' ? <AgentGroup rows={item.rows} session={session} /> : <FoldRow session={session} item={item} />}</Depth>
        </div>
      ))}
    </Stored.Provider>
  )
}

/** A message and the end of a turn have buttons in a session, which belong to it. */
function One({ row, session }: { row: Row; session: string }) {
  if (row.kind === 'user' && !row.from) {
    return (
      <div className="flex flex-col items-end gap-1 pb-3">
        <SentFiles images={row.images} files={[]} />
        {row.text && <Said body={row.text} session={session} id={row.key} />}
      </div>
    )
  }
  if (row.kind !== 'end') return <RowView row={row} session={session} />
  const failed = row.status === 'error' || row.status === 'failed'
  return (
    <>
      {row.error && <RowView row={{ kind: 'note', key: row.key, tone: 'error', text: row.error }} session={session} />}
      <p className={failed ? 'pt-1 text-xs text-destructive' : row.status === 'interrupted' ? 'pt-1 text-xs text-faint' : 'sr-only'}>{row.status === 'interrupted' ? 'Stopped' : failed ? 'Failed' : row.durationMs ? `Worked for ${duration(row.durationMs)}` : 'Done'}</p>
    </>
  )
}
