import { useQuery } from '@tanstack/react-query'
import { AlertTriangle } from 'lucide-react'
import { Page, pageRow, useWeb, WaitingLines } from '@/features/settings'
import { useAccess } from '@/models/access'
import { addToDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, EmptyState } from '@/ui'
import type { Issue } from '@shared/rest/issues'
import { missing, promptFor } from './words'

/** The Linear issues assigned to the person. Start puts one in a new session's message box; nothing is sent. */
export function IssuesPage() {
  const web = useWeb()
  const { role } = useAccess()
  // Again each time the person comes back: they may have connected Linear, or moved an issue there.
  const issues = useQuery({ queryKey: ['issues'], queryFn: () => call('issues.mine'), refetchOnMount: 'always', refetchOnWindowFocus: 'always', retry: false })
  const needs = missing((issues.error as { code?: string } | null)?.code, role !== 'member')
  const start = (issue: Issue) => {
    addToDraft('home', promptFor(issue))
    navigate('home', {})
  }
  return (
    <Page title="Linear issues">
      {issues.isPending ? (
        <WaitingLines what="your issues" />
      ) : needs ? (
        <EmptyState title={needs.title} description={needs.description} action={needs.fix && <Button variant="primary" onClick={() => navigate('settings', { section: needs.fix!.section })}>{needs.fix.label}</Button>} />
      ) : !issues.data ? (
        <EmptyState icon={AlertTriangle} title="Couldn't load your issues" description={issues.error?.message} action={<Button loading={issues.isFetching} onClick={() => void issues.refetch()}>Try again</Button>} />
      ) : issues.data.length === 0 ? (
        <EmptyState title="No issues assigned to you" description="Issues assigned to you in Linear show here." />
      ) : (
        <ul className="animate-fade @container flex flex-col gap-px">
          {issues.data.map((issue) => (
            <li key={issue.id} className={pageRow}>
              <button type="button" disabled={!issue.url} title="Open in Linear" onClick={() => web.openUrl(issue.url)} className="flex min-w-0 flex-1 flex-col items-start gap-0.5 py-1.5 text-left text-sm @md:flex-row @md:items-baseline @md:gap-3">
                <span className="min-w-18 shrink-0 text-faint tabular-nums">{issue.id}</span>
                <span title={issue.title} className="min-w-0 font-medium wrap-anywhere text-foreground">{issue.title}</span>
              </button>
              {issue.state && <Badge>{issue.state}</Badge>}
              <Button size="sm" aria-label={`Start a session for ${issue.id}`} onClick={() => start(issue)}>
                Start
              </Button>
            </li>
          ))}
        </ul>
      )}
    </Page>
  )
}
