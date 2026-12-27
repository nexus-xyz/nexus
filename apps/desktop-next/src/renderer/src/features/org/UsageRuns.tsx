import { useInfiniteQuery } from '@tanstack/react-query'
import { Copy, MoreHorizontal } from 'lucide-react'
import { useState } from 'react'
import { Loaded, Section, Table, useWeb } from '@/features/settings'
import { modelName } from '@/lib/format'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Select } from '@/ui'
import type { AgentRun, AgentRuns } from '@shared/rest/analytics'
import { count, tokens, usd, when } from './format'
import { payer, resumeCommand, runAgent } from './runWords'
import { daysOf, RangeSelect, useView } from './usageDays'
import { Export, useExportsPassed } from './UsageExport'
import { spell } from './usageWords'

const STATUSES = [
  { value: 'all', label: 'Any status' },
  { value: 'running', label: 'Running' },
  { value: 'succeeded', label: 'Done' },
  { value: 'failed', label: 'Failed' },
  { value: 'interrupted', label: 'Stopped' },
  { value: 'lost', label: 'Lost contact' },
]
const statusOf = (r: AgentRun) => (r.status === 'failed' && r.exitCode !== null ? `Failed · exit ${r.exitCode}` : (STATUSES.find((s) => s.value === r.status)?.label ?? r.status))
const Status = ({ run }: { run: AgentRun }) => <Badge tone={run.status === 'failed' || run.status === 'lost' ? 'danger' : 'neutral'}>{statusOf(run)}</Badge>
const lasted = (r: AgentRun) => (r.durationMs === null ? '–' : `${r.status === 'lost' ? 'at least ' : ''}${spell(r.durationMs)}`)

/** What it used: money from the budget, or what an agent on its own plan reported. */
function used(r: AgentRun): string {
  const calls = r.calls === null ? '' : `${count(r.calls)} ${r.calls === 1 ? 'call' : 'calls'}`
  if (r.via === 'nexus') return [calls, r.costUsd !== null && r.calls ? usd(r.costUsd) : ''].filter(Boolean).join(' · ') || '–'
  if (r.calls === null) return 'Not reported'
  return [calls, r.inputTokens !== null && `${tokens(r.inputTokens)} in`, r.outputTokens !== null && `${tokens(r.outputTokens)} out`, r.estimateUsd !== null && `about ${usd(r.estimateUsd)} on plan`].filter(Boolean).join(' · ')
}

function footOf(t: AgentRuns['totals']): string | undefined {
  if (!t || (!t.calls && !t.planSessions)) return undefined
  const silent = t.planSessions - t.planReported
  return [
    t.calls > 0 && `${count(t.calls)} calls through Nexus${t.costUsd === null ? '' : `, ${usd(t.costUsd)} from the budget`}.`,
    t.planSessions > 0 && `${count(t.planSessions)} on people's own plans${t.planEstimateUsd === null ? '' : `, about ${usd(t.planEstimateUsd)}, not charged`}.`,
    silent > 0 && `${count(silent)} did not report.`,
  ]
    .filter(Boolean)
    .join(' ')
}

const copy = (text: string) => void navigator.clipboard.writeText(text).then(() => notify('Copied'))

/** Every run of a coding agent in the organization, newest first. */
export function UsageRuns() {
  const range = useView((s) => s.range)
  const person = useView((s) => s.filters.person)
  const [status, setStatus] = useState('all')
  const exports = useExportsPassed()
  const web = useWeb()
  const narrowed = { ...daysOf(range), person, status: status === 'all' ? undefined : status }
  const runs = useInfiniteQuery({
    queryKey: ['usage', 'runs', narrowed],
    queryFn: ({ pageParam }) => call('analytics.runs', { ...narrowed, cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
  })
  const names = new Map(runs.data?.pages.flatMap((p) => p.runs).map((r) => [r.userId, r.person]))
  if (person && !names.has(person)) names.set(person, person)
  names.delete('')
  return (
    <Section
      anchor="agent-sessions"
      foot={footOf(runs.data?.pages[0]?.totals ?? null)}
      action={
        <div className="flex min-w-0 flex-wrap items-center justify-end gap-2">
          {exports ? (
            <Export name="agent-sessions" params={{ what: 'agents/sessions', ...narrowed }} />
          ) : (
            <Button size="sm" onClick={() => web.open('/usage/calls?view=sessions')}>
              Export on the website
            </Button>
          )}
          <Select label="Person" value={person ?? 'all'} onValueChange={(value) => useView.setState((s) => ({ filters: { ...s.filters, person: value === 'all' ? undefined : value } }))} options={[{ value: 'all', label: 'Anyone' }, ...[...names].map(([value, label]) => ({ value, label }))]} />
          <Select label="Status" value={status} onValueChange={setStatus} options={STATUSES} />
          <RangeSelect />
        </div>
      }
    >
      <Loaded query={runs} what="the agent sessions">
        {(data) => (
          <>
            <Table
              label="Agent sessions"
              rows={data.pages.flatMap((p) => p.runs)}
              rowKey={(r) => r.id}
              empty="No agent sessions match."
              columns={[
                {
                  head: 'Person',
                  grow: true,
                  cell: (r) => (
                    <>
                      {r.person || '–'}
                      {r.cwd && <span className="block text-xs text-muted-foreground">{r.cwd}</span>}
                      {/* A narrow page has no room for more columns: what they say goes under the name. */}
                      <span className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground lg:hidden">
                        {when(r.startedAt)} · {runAgent(r.agent)} · {used(r)} <Status run={r} />
                      </span>
                    </>
                  ),
                },
                {
                  head: 'Agent',
                  wide: true,
                  cell: (r) => (
                    <>
                      {runAgent(r.agent)}
                      <span className="block text-xs text-muted-foreground">
                        {modelName(r.model)} · {payer(r)}
                      </span>
                    </>
                  ),
                },
                {
                  head: 'Started',
                  wide: true,
                  cell: (r) => (
                    <>
                      {when(r.startedAt)}
                      <span className="block text-xs text-muted-foreground">{lasted(r)}</span>
                    </>
                  ),
                },
                {
                  head: 'Status',
                  wide: true,
                  cell: (r) => (
                    <>
                      <Status run={r} />
                      <span className="block max-w-44 min-w-36 text-xs whitespace-normal text-muted-foreground">{used(r)}</span>
                    </>
                  ),
                },
                {
                  head: '',
                  cell: (r) => {
                    const resume = resumeCommand(r)
                    return (
                      <Menu>
                        <MenuTrigger asChild>
                          <IconButton size="sm" icon={MoreHorizontal} label={`Copy from the session of ${r.person || 'no one'} at ${when(r.startedAt)}`} tooltip={false} />
                        </MenuTrigger>
                        <MenuContent align="end">
                          {resume && (
                            <MenuItem icon={Copy} onSelect={() => copy(resume)}>
                              Copy resume command
                            </MenuItem>
                          )}
                          <MenuItem icon={Copy} onSelect={() => copy(r.id)}>
                            Copy session ID
                          </MenuItem>
                        </MenuContent>
                      </Menu>
                    )
                  },
                },
              ]}
            />
            {runs.hasNextPage && (
              <div className="flex justify-center py-3">
                <Button size="sm" loading={runs.isFetchingNextPage} onClick={() => void runs.fetchNextPage()}>
                  Older
                </Button>
              </div>
            )}
          </>
        )}
      </Loaded>
    </Section>
  )
}
