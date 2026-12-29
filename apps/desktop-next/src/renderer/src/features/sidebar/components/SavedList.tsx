import { memo } from 'react'
import { useOffline } from '@/features/safety'
import { exactTime, timeOfDay } from '@/lib/format'
import { isListed, retryLists, useHeard, useLists, useSaved, useWorkspaceProject, type SavedRow } from '@/models/sessions'
import { platform } from '@/services/platform'
import { Button } from '@/ui'

const dayOf = (at: Date) => at.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })

/** The sessions of a server that has not answered, as they were last saved. Words only: nothing here is live. */
export const SavedList = memo(function SavedList() {
  const { sessions, projects } = useSaved()
  const [local, cloud] = [useLists((s) => isListed(s, 'local') && !s.unsure), useLists((s) => isListed(s, 'cloud'))]
  const failed = useLists((s) => !!(s.failed.cloud || s.failed.local))
  const workspace = useWorkspaceProject()
  const away = sessions.filter(({ server }) => (server === 'cloud' ? !cloud : !local && platform().has.localEngine))
  const heard = useHeard([...new Set(away.map(({ server }) => server))])
  const offline = useOffline()
  if (away.length === 0) return null
  const at = heard === undefined ? undefined : new Date(heard)

  const groups = new Map<string, SavedRow[]>()
  for (const row of away) {
    const folder = projects.find(({ id }) => id === row.project)
    const group = folder?.group && projects.find(({ id }) => id === folder.group)
    const name = row.server === 'nexus' ? 'Nexus' : row.project === workspace ? '' : (group || folder)?.name ?? ''
    groups.set(name, [...(groups.get(name) ?? []), row])
  }
  return (
    <section aria-label="Last saved sessions">
      <div className="flex items-center gap-2 px-2 py-1">
        <p role="status" className="min-w-0 flex-1 text-xs text-secondary">
          {offline ? 'Offline · ' : ''}
          {at ? (
            <time dateTime={at.toISOString()} title={exactTime(at.toISOString())}>
              Last updated {at.toDateString() === new Date().toDateString() ? timeOfDay(at.toISOString()) : dayOf(at)}
            </time>
          ) : (
            'Saved list'
          )}
        </p>
        {failed && (
          <Button size="sm" onClick={retryLists}>
            Try again
          </Button>
        )}
      </div>
      {/* Sessions in no project come first, as in the live list. */}
      {[...groups].sort(([a], [b]) => Number(a !== '') - Number(b !== '')).map(([name, rows]) => (
        <div key={name}>
          {name && <h3 title={name} className="mt-2 flex h-row items-center truncate pr-2 pl-8 text-row font-medium text-muted-foreground">{name}</h3>}
          <ul>
            {rows.map((row) => (
              <li key={row.id} className="flex h-line items-center pr-2 pl-8 text-row text-faint">
                <span title={row.title} className="fade-end min-w-0 flex-1">{row.title}</span>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </section>
  )
})
