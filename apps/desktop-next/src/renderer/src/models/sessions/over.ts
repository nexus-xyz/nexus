import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Row } from './timeline'

// A cloud session can end while its agent works, and its log then stops in the middle of a turn. No event says so: only
// its row does. So what still ran there is shown as stopped, and a line under it says the end.

/** A cloud session takes nothing more after it, and asks nothing more: what waits there never goes. */
export const hasEnded = (server: string | undefined, state: string | undefined) => server === 'cloud' && (state === 'failed' || state === 'stopped')

/** Whether there is a turn to stop. A start that waits for its person's sign-in has one, and is not `busy` while its machine sleeps. */
export const hasTurn = (row: Pick<SessionRow, 'busy' | 'state' | 'openPrompts'> | undefined) => !!row && (row.busy || (row.state === 'starting' && row.openPrompts > 0))

const closed = new WeakMap<Row, Row>()
/** The row with nothing in it that still goes on. The same row, the same answer. */
function close(row: Row): Row {
  const known = closed.get(row)
  if (known) return known
  let made = row
  if (row.kind === 'tool') {
    const children = row.children.map(close)
    const runs = row.state === 'running' || row.state === 'waiting'
    if (runs || children.some((child, at) => child !== row.children[at])) made = { ...row, children, state: runs ? 'stopped' : row.state }
  } else if ((row.kind === 'text' || row.kind === 'thinking') && row.streaming) made = { ...row, streaming: false }
  closed.set(row, made)
  return made
}

const END: Row = { kind: 'note', key: 'over', tone: 'error', text: 'This session ended. Start a new session to continue.' }
const CUT: Row = { kind: 'note', key: 'over', tone: 'error', text: 'This session ended before the agent finished. Start a new session to continue.' }

/** What an ended session shows, and the line that says the end, unless its last turn says that it failed. */
export function overRows(rows: readonly Row[], cut: boolean): { rows: readonly Row[]; says: readonly Row[] } {
  const last = rows.at(-1)
  const said = !cut && ((last?.kind === 'end' && (last.status === 'failed' || last.status === 'error')) || (last?.kind === 'note' && last.tone === 'error'))
  return { rows: rows.map(close), says: said || rows.length === 0 ? [] : [cut ? CUT : END] }
}
