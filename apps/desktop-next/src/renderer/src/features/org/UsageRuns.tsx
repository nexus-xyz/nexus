import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { Copy, MoreHorizontal } from 'lucide-react'
import { Loaded, Section, Table } from '@/features/settings'
import { modelName } from '@/lib/format'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, IconButton, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import type { AgentRun, AgentRuns } from '@shared/rest/analytics'
import { count, estimateOf, tokens, usd, when } from './format'
import { payer, resumeCommand, runAgent } from './runWords'
import { runFold } from './tableFolds'
import { daysOf, RangeSelect, useView } from './usageDays'
import { Export } from './UsageExport'
import { FILTER_GRID, Pick, PickTeam, WIDE } from './UsageFilters'
import { spell } from './usageWords'

const STATUSES = [
  { value: 'running', label: 'Running' },
  { value: 'succeeded', label: 'Done' },
  { value: 'failed', label: 'Failed' },
  { value: 'interrupted', label: 'Stopped' },
  { value: 'lost', label: 'Lost contact' },
]
/** The agents that report their sessions. */
const RUN_AGENTS = ['claude', 'codex', 'antigravity', 'opencode', 'grok']
const VIAS = [
  { value: 'nexus', label: 'Nexus' },
  { value: 'subscription', label: 'Own plan' },
  { value: 'ori', label: 'Own OpenRouter account' },
]
const statusOf = (r: AgentRun) => (r.status === 'failed' && r.exitCode !== null ? `Failed · exit ${r.exitCode}` : (STATUSES.find((s) => s.value === r.status)?.label ?? r.status))
const Status = ({ run }: { run: AgentRun }) => <Badge tone={run.status === 'failed' || run.status === 'lost' ? 'danger' : 'neutral'}>{statusOf(run)}</Badge>
const lasted = (r: AgentRun) => (r.durationMs === null ? '–' : `${r.status === 'lost' ? 'at least ' : ''}${spell(r.durationMs)}`)

/** What it used: money from the budget, or what an agent on its own plan reported. */
function used(r: AgentRun): string {
  const calls = r.calls === null ? '' : `${count(r.calls)} ${r.calls === 1 ? 'call' : 'calls'}`
  if (r.via === 'nexus') return [calls, r.costUsd !== null && r.calls ? usd(r.costUsd) : ''].filter(Boolean).join(' · ') || '–'
  if (r.calls === null) return 'Not reported'
  return [calls, r.inputTokens !== null && `${tokens(r.inputTokens)} in`, r.outputTokens !== null && `${tokens(r.outputTokens)} out`, r.estimateUsd !== null && `about ${estimateOf(r.estimateUsd)} on plan`].filter(Boolean).join(' · ')
}

function footOf(t: AgentRuns['totals']): string | undefined {
  if (!t || (!t.calls && !t.planSessions)) return undefined
  const silent = t.planSessions - t.planReported
  return [
    t.calls > 0 && `${count(t.calls)} calls through Nexus${t.costUsd === null ? '' : `, ${usd(t.costUsd)} from the budget`}.`,
    t.planSessions > 0 && `${count(t.planSessions)} on people's own plans${t.planEstimateUsd === null ? '' : `, about ${estimateOf(t.planEstimateUsd)}, not charged`}.`,
    silent > 0 && `${count(silent)} did not report.`,
  ]
    .filter(Boolean)
    .join(' ')
}

const copy = (text: string) => void navigator.clipboard.writeText(text).then(() => notify('Copied'))

/** Every run of a coding agent in the organization, newest first. */
export function UsageRuns() {
  const range = useView((s) => s.range)
  const { person, team, status, agent, via } = useView((s) => s.filters)
  const narrowed = { ...daysOf(range), person, team, status, agent, via }
  const runs = useInfiniteQuery({
    queryKey: ['usage', 'runs', narrowed],
    queryFn: ({ pageParam }) => call('analytics.runs', { ...narrowed, cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
  })
  const budgets = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') })
  const names = new Map(budgets.data?.people.map((p) => [p.userId, p.name]))
  for (const page of runs.data?.pages ?? []) {
    for (const run of page.runs) if (run.person && !names.get(run.userId)) names.set(run.userId, run.person)
  }
  if (person && !names.get(person)) names.set(person, 'Selected person')
  names.delete('')
  return (
    <>
      <div className="@container mb-2.5">
        <div className={FILTER_GRID}>
          <RangeSelect className={WIDE} />
          <Pick className={WIDE} by="agent" label="Agent" any="Any agent" options={RUN_AGENTS.map((value) => ({ value, label: runAgent(value) }))} />
          <Pick className={WIDE} by="via" label="Billed to" any="Any billing" options={VIAS} />
          <PickTeam className={WIDE} />
          <Pick className={WIDE} by="person" label="Person" any="Anyone" options={[...names].map(([value, label]) => ({ value, label }))} />
          <Pick className={WIDE} by="status" label="Status" any="Any status" options={STATUSES} />
        </div>
      </div>
      <Section anchor="agent-sessions" foot={footOf(runs.data?.pages[0]?.totals ?? null)} action={<Export name="agent-sessions" params={{ what: 'agents/sessions', ...narrowed }} />}>
      <Loaded query={runs} what="the agent sessions">
          {(data) => (
          <>
            <Table
              figures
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
                      <span className="hidden flex-wrap items-center gap-x-2 text-xs text-muted-foreground @max-3xl:flex">
                        {runFold(r, lasted(r), used(r))} <Status run={r} />
                      </span>
                    </>
                  ),
                },
                {
                  head: 'Agent',
                  wide: 'very',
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
                  wide: 'very',
                  cell: (r) => (
                    <>
                      {when(r.startedAt)}
                      <span className="block text-xs text-muted-foreground">{lasted(r)}</span>
                    </>
                  ),
                },
                {
                  head: 'Status',
                  wide: 'very',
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
    </>
  )
}
