import { useQuery } from '@tanstack/react-query'
import type { NotificationPage } from '@shared/rest/inbox'
import { useEffect, useMemo, useState } from 'react'
import { useAccess } from '@/models/access'
import { kept } from '@/models/kept'
import { isStart, useLists, useWorkspaceProject } from '@/models/sessions'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { type Entry, markedRows, type Marks, sessionEntries } from './items'

const POLL = 60_000

/** The first page of what is unread. The rail's dot, the count and the Inbox (./pages.ts) share this one reading. */
export const NEWEST = { queryKey: ['inbox', 'newest'], queryFn: () => call('inbox.list', { unread: true }), refetchInterval: POLL, retry: false }
export function useNewest<T>(select: (page: NotificationPage) => T): T | undefined {
  const { signedIn } = useAccess()
  return useQuery({ ...NEWEST, enabled: signedIn, select }).data
}

/** How many notifications are unread, as far as the first page says. */
export const useUnread = (): number => useNewest((page) => page.items.length) ?? 0

/**
 * Whether something is unread that came since this device's first look: the rail's dot says "new". What was unread
 * before is in the Inbox, with its count, and is not news on the first minute.
 */
export function useNewUnread(): boolean {
  const { signedIn } = useAccess()
  const held = useMarks((s) => s.code)
  useEffect(() => {
    if (signedIn && !held) useMarks.put('code', { baseline: now(), items: {} })
  }, [signedIn, held])
  const since = held?.baseline
  return useNewest((page) => page.items.some((item) => since !== undefined && Date.parse(item.at) > since)) ?? false
}

/** What the person read or put away of their sessions' rows, on this device. `baseline`: the first look. */
const useMarks = kept<Marks>('inbox')

/** The person's Code sessions as rows of the Inbox, and how to mark them. */
export function useSessionEntries(): { entries: Entry[]; mark(ids: string[], what: 'read' | 'done'): void } {
  const sessions = useLists((s) => s.sessions)
  const beside = useLists((s) => s.beside)
  const projects = useLists((s) => s.projects)
  const workspace = useWorkspaceProject()
  const held = useMarks((s) => s.code)
  const [first] = useState<Marks>(() => ({ baseline: now(), items: {} }))
  const marks = held ?? first
  useEffect(() => {
    if (!held) useMarks.put('code', first)
  }, [held, first])
  const entries = useMemo(() => {
    const rows = [...sessions.values()].map(({ row }) => row).filter((row) => !beside.has(row.id) && !isStart(row.id))
    // The folder for sessions with no project is no project.
    return sessionEntries(rows, new Map(projects.filter(({ id }) => id !== workspace).map((p) => [p.id, p.name])), marks, now())
  }, [sessions, beside, projects, workspace, marks])
  return { entries, mark: (ids, what) => useMarks.put('code', markedRows(marks, ids, what, now())) }
}
