import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { ArrowDown, ArrowUp, ChevronRight, X } from 'lucide-react'
import { Fragment, useEffect, useState } from 'react'
import { Loaded, Section, Table } from '@/features/settings'
import { modelName } from '@/lib/format'
import { useSignedIn } from '@/models/account'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, Dialog, IconButton, SearchField, Segmented } from '@/ui'
import type { Call } from '@shared/rest/usage'
import { count, tokens, when } from './format'
import { callSource, capital, fundedBy, PRODUCTS } from './runWords'
import { type CallFilters, daysOf, RangeSelect, useAsked, useView } from './usageDays'
import { Export } from './UsageExport'
import { FILTER_GRID, Pick, PickTeam, setFilters, WIDE } from './UsageFilters'
import { UsageRuns } from './UsageRuns'

/** A call's state in words. */
const stateOf = (c: Call) =>
  c.status === 'settled' ? 'Done' : c.status === 'failed' ? 'Failed' : c.status === 'refused' ? `Blocked · ${c.level === 'person' ? 'person limit' : c.level === 'team' ? 'team limit' : 'budget'}` : 'Stopped'

const STATUSES = [
  { value: 'settled', label: 'Done' },
  { value: 'failed', label: 'Failed' },
  { value: 'refused', label: 'Blocked by a limit' },
  { value: 'released', label: 'Stopped' },
]

const Status = ({ call: c }: { call: Call }) => <Badge tone={c.status === 'settled' ? 'neutral' : 'danger'}>{stateOf(c)}</Badge>

/** The filters that something else pressed: each says itself, and goes with one press. */
const CHIPS: [keyof CallFilters, (value: string) => string][] = [
  ['provider', (provider) => `Provider: ${provider}`],
  ['session', () => 'Selected session'],
]

const SHOWN = [
  { value: 'calls', label: 'Calls' },
  { value: 'runs', label: 'Agent sessions' },
]

export function UsageCalls() {
  useAsked()
  const runs = useView((s) => s.runs)
  return (
    <>
      <div className="mb-3 flex">
        <Segmented size="sm" label="Show" value={runs ? 'runs' : 'calls'} onValueChange={(value) => useView.setState(({ filters }) => ({ runs: value === 'runs', filters: { ...filters, status: undefined } }))} options={SHOWN} />
      </div>
      {runs ? <UsageRuns /> : <ModelCalls />}
    </>
  )
}

/** Every call, newest first. */
function ModelCalls() {
  const filters = useView((s) => s.filters)
  const range = useView((s) => s.range)
  const asked = useView((s) => s.call)
  // Agent and billing narrow the agent sessions only.
  const { day: on, agent: _agent, via: _via, ...of } = filters
  const narrowed = { ...of, ...(on ? { from: on, to: on } : daysOf(range)) }
  const [pressed, setPressed] = useState<Call | null>(null)
  // The call an address names, until it is closed or another is opened.
  const named = useQuery({ queryKey: ['usage', 'call', asked], queryFn: () => call('usage.call', { id: asked! }), enabled: !!asked })
  const open = pressed ?? (asked ? named.data : null) ?? null
  const setOpen = (one: Call | null) => {
    setPressed(one)
    if (asked) useView.setState({ call: undefined })
  }
  const calls = useInfiniteQuery({
    queryKey: ['usage', 'calls', narrowed],
    queryFn: ({ pageParam }) => call('usage.calls', { cursor: pageParam || undefined, ...narrowed }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
    // New calls come in by themselves, until older ones are open too: a reload of all of them would move what is read.
    refetchInterval: ({ state }) => (state.data?.pages.length === 1 ? 30_000 : false),
  })
  // A call names no one: the names are the budgets'.
  const budgets = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') })
  const person = (id: string) => budgets.data?.people.find((p) => p.userId === id)?.name ?? (id || '–')
  // Which agent each session ran: a call names only the session.
  const sessions = useQuery({ queryKey: ['usage', 'run-agents'], queryFn: () => call('analytics.runs', { limit: 200 }) })
  const agents = new Map(sessions.data?.runs.map((r) => [r.id, r.agent]))
  const source = (c: Call) => callSource(c, agents)
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), enabled: !!open?.teamId })
  const listed = calls.data?.pages.flatMap((p) => p.calls) ?? []
  const at = listed.findIndex((c) => c.id === open?.id)
  return (
    <div data-anchor="calls">
      <div className="@container mb-2.5 grid min-w-0 gap-2">
        <div className="flex min-w-0 flex-wrap items-start gap-2">
          <FindCall said={asked && (named.data === null ? NO_CALL : named.isError ? `The call didn't load: ${named.error.message}` : undefined)} found={setOpen} />
          <div className="ml-auto flex flex-wrap items-center justify-end gap-2">
            <Export name="calls" params={{ what: 'spend/calls', ...narrowed }} />
          </div>
        </div>
        <div className={FILTER_GRID}>
          <RangeSelect className={WIDE} one={{ day: on, pick: (day) => setFilters({ ...filters, day }) }} />
          <PickSeen by="model" any="Any model" />
          <PickSeen by="product" any="Any product" />
          <PickTeam className={WIDE} />
          <Pick className={WIDE} by="person" label="Person" any="Anyone" options={(budgets.data?.people ?? []).map((p) => ({ value: p.userId, label: p.name }))} />
          <Pick className={WIDE} by="status" label="Status" any="Any status" options={STATUSES} />
        </div>
      </div>
      <Section>
        <Loaded query={calls} what="the calls">
          {() => (
            <>
              {CHIPS.some(([key]) => filters[key]) && (
                <div className="flex flex-wrap items-center gap-2 py-2">
                  {CHIPS.map(([key, say]) => {
                    const value = filters[key]
                    return (
                      value && (
                        <Button key={key} size="sm" icon={X} onClick={() => setFilters({ ...filters, [key]: undefined })} aria-label={`Clear the filter on ${say(value)}`}>
                          {say(value)}
                        </Button>
                      )
                    )
                  })}
                </div>
              )}
              <Table
                figures
                label="Calls"
                rows={listed}
                rowKey={(c) => c.id}
                empty="No calls match."
                columns={[
                  { head: 'Time', wide: 'very', cell: (c) => when(c.at) },
                  {
                    head: 'Person',
                    grow: true,
                    cell: (c) => (
                      <>
                        {person(c.userId)}
                        {/* A narrow page has no room for more columns: what they say goes under the name. */}
                        <span className="hidden flex-wrap items-center gap-x-2 text-xs text-muted-foreground @max-3xl:flex">
                          {when(c.at)} · {source(c)} · {c.model ? modelName(c.model) : '–'} <Status call={c} />
                        </span>
                      </>
                    ),
                  },
                  {
                    head: 'From',
                    wide: 'very',
                    cell: (c) => (
                      <>
                        {source(c)}
                        <span className="block text-xs text-muted-foreground">{c.model ? modelName(c.model) : '–'}</span>
                      </>
                    ),
                  },
                  { head: 'Status', wide: 'very', cell: (c) => <Status call={c} /> },
                  { head: 'Tokens in / out', end: true, wide: 'very', cell: (c) => `${c.inputTokens === null ? '–' : tokens(c.inputTokens)} / ${c.outputTokens === null ? '–' : tokens(c.outputTokens)}` },
                  { head: 'Cost', end: true, cell: (c) => (Number(c.costUsd) ? `$${c.costUsd}` : '$0') },
                  {
                    head: '',
                    cell: (c) => (
                      <IconButton size="sm" icon={ChevronRight} label={`Details of the call at ${when(c.at)}`} onClick={() => setOpen(c)} />
                    ),
                  },
                ]}
              />
              {calls.hasNextPage && (
                <div className="flex justify-center py-3">
                  <Button size="sm" loading={calls.isFetchingNextPage} onClick={() => void calls.fetchNextPage()}>
                    Older
                  </Button>
                </div>
              )}
            </>
          )}
        </Loaded>
        {open && (
          <CallDetail
            call={open}
            from={source(open)}
            person={person(open.userId)}
            team={open.teamId && (teams.data?.find((t) => t.id === open.teamId || t.slug === open.teamId)?.name ?? open.teamId)}
            place={at < 0 ? undefined : { at, of: listed.length, go: (by) => listed[at + by] && setOpen(listed[at + by]!) }}
            close={() => setOpen(null)}
          />
        )}
      </Section>
    </div>
  )
}

/** A filter by model or product: those that were called in the last 90 days. */
function PickSeen({ by, any }: { by: 'model' | 'product'; any: string }) {
  const seen = useQuery({ queryKey: ['usage', '90d', by, undefined, false], queryFn: () => call('usage.report', { ...daysOf('90d'), groupBy: by }) })
  const options = (seen.data?.groups ?? []).filter((g) => g.key !== 'others' && g.key !== 'unassigned').map((g) => ({ value: g.key, label: g.label }))
  return <Pick className={WIDE} by={by} label={by === 'model' ? 'Model' : 'Product'} any={any} options={options} />
}

/** One call by its id, as an error message or a log names it. */
const NO_CALL = 'No call has this ID.'
function FindCall({ said, found }: { /** Of the one that the address names. */ said?: string; found(call: Call): void }) {
  const [id, setId] = useState('')
  const [state, setState] = useState<{ busy?: boolean; said?: string }>({})
  const find = async () => {
    setState({ busy: true })
    try {
      const one = await call('usage.call', { id: id.trim() })
      setState(one ? {} : { said: NO_CALL })
      if (one) found(one)
    } catch (error) {
      setState({ said: `The call didn't load: ${(error as Error).message}` })
    }
  }
  return (
    <form
      className="flex max-w-80 min-w-40 flex-1 flex-wrap items-center gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (id.trim() && !state.busy) void find()
      }}
    >
      <SearchField
        aria-label="Find a call by ID"
        placeholder="Call ID"
        value={id}
        onChange={(e) => {
          setId(e.target.value)
          setState({})
        }}
        className="h-7! min-w-0 flex-1"
      />
      {(state.said ?? said) && (
        <span role="status" className="basis-full text-sm break-words text-muted-foreground">
          {state.said ?? said}
        </span>
      )}
    </form>
  )
}

/** Every digit that says something, and at least the cents: a call often costs less than one. */
const amount = (usd: string) => usd && `$${usd.replace(/(\.\d\d\d*?)0+$/, '$1')}`

/** To the second, as a log has it. */
const exact = (at: string) => (at ? new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'long' }) : '')

/** Everything the ledger recorded of one call. */
function CallDetail({ call: c, from, person, team, place, close }: { call: Call; from: string; person: string; team: string; /** Where it is in the list, and the way to the ones beside it. */ place?: { at: number; of: number; go(by: 1 | -1): void }; close(): void }) {
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return
      if (e.key === 'j') place?.go(1)
      if (e.key === 'k') place?.go(-1)
    }
    window.addEventListener('keydown', press)
    return () => window.removeEventListener('keydown', press)
  })
  const gateway = useSignedIn()?.gateway ?? ''
  const curl = (id: string) => `curl -H "Authorization: Bearer $NEXUS_API_KEY" ${gateway}/v1/spend/calls/${encodeURIComponent(id)}`
  const facts: [string, string][] = [
    ['Time', exact(c.at)],
    ['Person', person],
    ['Team', team],
    ['Status', stateOf(c)],
    ['From', from],
    ['Product', [PRODUCTS[c.product] ?? c.product, c.capability].filter(Boolean).join(' › ')],
    ['Model', c.model],
    ['Provider', c.provider],
    ['Paid by', fundedBy(c.fundedBy)],
    ['Agent session', c.agentSessionId],
    ['Nexus session', c.chatSessionId],
    ['Tokens in / out', `${c.inputTokens === null ? '–' : count(c.inputTokens)} / ${c.outputTokens === null ? '–' : count(c.outputTokens)}`],
    ['Total', amount(c.costUsd)],
    ['Reserved before the call', amount(c.reservedUsd)],
    ['Call ID', c.id],
  ]
  const why: [string, string][] = [
    ['Reason', capital(c.why.reason)],
    ['Level', capital(c.level)],
    ['Limit', amount(c.why.limitUsd)],
    ['Asked to hold', amount(c.why.askedUsd)],
    ['Over by', amount(c.why.overUsd)],
    ['Period', capital(c.why.period)],
  ]
  const session = c.agentSessionId
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Call, ${when(c.at)}`}
      footer={
        <div className="flex flex-wrap items-center justify-end gap-2">
          {c.chatSessionId && (
            <Button
              variant="ghost"
              onClick={() => {
                close()
                navigate('session', { session: c.chatSessionId })
              }}
            >
              Open session
            </Button>
          )}
          {session && (
            <Button
              variant="ghost"
              onClick={() => {
                setFilters({ session })
                close()
              }}
            >
              All calls of this session
            </Button>
          )}
          <Button onClick={() => void navigator.clipboard.writeText(curl(c.id))}>Copy as curl</Button>
          <Button onClick={() => void navigator.clipboard.writeText(c.id)}>Copy ID</Button>
          <Button variant="primary" onClick={close}>
            Close
          </Button>
        </div>
      }
    >
      {place && (
        <div className="-ml-1.5 flex items-center gap-1 text-hint text-muted-foreground tabular-nums">
          <IconButton size="sm" icon={ArrowUp} label="Previous call" tooltip={false} disabled={place.at === 0} onClick={() => place.go(-1)} />
          <IconButton size="sm" icon={ArrowDown} label="Next call" tooltip={false} disabled={place.at === place.of - 1} onClick={() => place.go(1)} />
          {count(place.at + 1)} of {count(place.of)}
        </div>
      )}
      <FactList facts={facts} />
      {c.status !== 'settled' && why.some(([, value]) => value) && (
        <>
          <h3 className="mt-4 mb-1 text-sm font-medium text-foreground">{c.status === 'refused' ? 'The limit that stopped it' : c.status === 'failed' ? 'Why it failed' : 'Why it was stopped'}</h3>
          <FactList facts={why} />
        </>
      )}
    </Dialog>
  )
}

/** Names and values; one without a value is left out. */
const FactList = ({ facts }: { facts: [string, string][] }) => (
  <dl className="selectable grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
    {facts
      .filter(([, value]) => value)
      .map(([name, value]) => (
        <Fragment key={name}>
          <dt className="text-muted-foreground">{name}</dt>
          <dd className="min-w-0 break-words text-foreground">{value}</dd>
        </Fragment>
      ))}
  </dl>
)
