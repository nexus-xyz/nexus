import { isStart, useLive, useReadOnly, useServerOf, useSessionRow } from '@/models/sessions'

/** Whether the session's agent has not begun: then a line under the first message says how far it is. */
export function useBegins(session: string): boolean {
  const starts = useLive(session, (s) => !!s.starts)
  const bare = useLive(session, (s) => s.loaded && s.settled.length === 0 && s.phase.kind !== 'ended')
  const row = useSessionRow(session)
  const cloud = useServerOf(session) === 'cloud' && row?.kind !== 'chat'
  const reads = useReadOnly(session)
  if (isStart(session)) return true
  // Of one that can only be read nothing is known of its machine, and nothing can be stopped.
  if (!row || row.archived || reads) return false
  // One that another device started has no words here, and tells of itself all the same.
  return (starts && (cloud || row.state !== 'failed')) || (cloud && bare && (row.state === 'starting' || row.state === 'failed'))
}
