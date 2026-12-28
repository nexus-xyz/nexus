import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { ChevronRight, X } from 'lucide-react'
import { Fragment, useState } from 'react'
import { Loaded, Section, Table } from '@/features/settings'
import { useSignedIn } from '@/models/account'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, Dialog, IconButton, SearchField, Segmented, Select } from '@/ui'
import type { Call } from '@shared/rest/usage'
import { day, when } from './format'
import { callSource } from './runWords'
import { type CallFilters, daysOf, useView } from './usageDays'
import { Export } from './UsageExport'
import { UsageRuns } from './UsageRuns'

/** A call's state in GPUI's words (usage/model.rs `Call::state`). */
const stateOf = (c: Call) =>
  c.status === 'settled' ? 'Done' : c.status === 'failed' ? 'Failed' : c.status === 'refused' ? `Blocked · ${c.level === 'person' ? 'person limit' : c.level === 'team' ? 'team limit' : 'budget'}` : 'Stopped'

const STATUSES = [
  { value: 'all', label: 'Any status' },
  { value: 'settled', label: 'Done' },
  { value: 'failed', label: 'Failed' },
  { value: 'refused', label: 'Blocked by a limit' },
]

const Status = ({ call: c }: { call: Call }) => <Badge tone={c.status === 'settled' ? 'neutral' : 'danger'}>{stateOf(c)}</Badge>

/** The filters that something else pressed: each says itself, and goes with one press. */
const CHIPS: [keyof CallFilters, (value: string) => string][] = [
  ['day', day],
  ['team', (team) => (team === 'unassigned' ? 'No team' : `Team: ${team}`)],
  ['session', () => 'Selected session'],
]
const setFilters = (filters: CallFilters) => useView.setState({ filters })

const SHOWN = [
  { value: 'calls', label: 'Calls' },
  { value: 'runs', label: 'Agent sessions' },
]

export function UsageCalls() {
  const runs = useView((s) => s.runs)
  return (
    <>
      <div className="mb-3 flex">
        <Segmented size="sm" label="Show" value={runs ? 'runs' : 'calls'} onValueChange={(value) => useView.setState({ runs: value === 'runs' })} options={SHOWN} />
      </div>
      {runs ? <UsageRuns /> : <ModelCalls />}
    </>
  )
}

/** Every call, newest first. */
function ModelCalls() {
  const filters = useView((s) => s.filters)
  const [status, setStatus] = useState('all')
  const { day: on, ...of } = filters
  const narrowed = { status: status === 'all' ? undefined : status, ...of, from: on, to: on }
  const [open, setOpen] = useState<Call | null>(null)
  const calls = useInfiniteQuery({
    queryKey: ['usage', 'calls', narrowed],
    queryFn: ({ pageParam }) => call('usage.calls', { cursor: pageParam || undefined, ...narrowed }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
  })
  // A call names no one: the names are the budgets'.
  const budgets = useQuery({ queryKey: ['usage', 'budgets'], queryFn: () => call('usage.budgets') })
  const person = (id: string) => budgets.data?.people.find((p) => p.userId === id)?.name ?? (id || '–')
  // Which agent each session ran: a call names only the session.
  const sessions = useQuery({ queryKey: ['usage', 'run-agents'], queryFn: () => call('analytics.runs', { limit: 200 }) })
  const agents = new Map(sessions.data?.runs.map((r) => [r.id, r.agent]))
  const source = (c: Call) => callSource(c, agents)
  return (
    <div data-anchor="calls">
      <div className="@container mb-2.5 grid min-w-0 gap-2">
        <div className="flex max-w-80 min-w-0 items-start gap-2">
          <FindCall found={setOpen} />
          <Export name="calls" params={{ what: 'spend/calls', ...narrowed }} />
        </div>
        <div className="grid grid-cols-4 gap-2 @max-[640px]:grid-cols-2 @max-[320px]:grid-cols-1">
          <Pick by="model" any="Any model" />
          <Pick by="product" any="Any product" />
          <Select className="w-full min-w-0!" label="Person" value={filters.person ?? 'all'} onValueChange={(person) => setFilters({ ...filters, person: person === 'all' ? undefined : person })} options={[{ value: 'all', label: 'Anyone' }, ...(budgets.data?.people ?? []).map((p) => ({ value: p.userId, label: p.name }))]} />
          <Select className="w-full min-w-0!" label="Status" value={status} onValueChange={setStatus} options={STATUSES} />
        </div>
      </div>
      <Section>
        <Loaded query={calls} what="the calls">
          {(data) => (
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
                label="Calls"
                rows={data.pages.flatMap((p) => p.calls)}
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
                          {when(c.at)} · {source(c)} · {c.model || '–'} <Status call={c} />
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
                        <span className="block text-xs text-muted-foreground">{c.model || '–'}</span>
                      </>
                    ),
                  },
                  { head: 'Status', wide: 'very', cell: (c) => <Status call={c} /> },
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
        {open && <CallDetail call={open} from={source(open)} person={person(open.userId)} close={() => setOpen(null)} />}
      </Section>
    </div>
  )
}

/** A filter by model or product: those that were called in the last 90 days. */
function Pick({ by, any }: { by: 'model' | 'product'; any: string }) {
  const filters = useView((s) => s.filters)
  const seen = useQuery({ queryKey: ['usage', '90d', by, undefined, false], queryFn: () => call('usage.report', { ...daysOf('90d'), groupBy: by }) })
  const picked = filters[by]
  const options = new Map((seen.data?.groups ?? []).filter((g) => g.key !== 'others' && g.key !== 'unassigned').map((g) => [g.key, g.label]))
  if (picked && !options.has(picked)) options.set(picked, picked)
  return <Select className="w-full min-w-0!" label={by === 'model' ? 'Model' : 'Product'} value={picked ?? 'all'} onValueChange={(value) => setFilters({ ...filters, [by]: value === 'all' ? undefined : value })} options={[{ value: 'all', label: any }, ...[...options].map(([value, label]) => ({ value, label }))]} />
}

/** One call by its id, as an error message or a log names it. */
function FindCall({ found }: { found(call: Call): void }) {
  const [id, setId] = useState('')
  const [state, setState] = useState<{ busy?: boolean; said?: string }>({})
  const find = async () => {
    setState({ busy: true })
    try {
      const one = await call('usage.call', { id: id.trim() })
      setState(one ? {} : { said: 'No call has this ID.' })
      if (one) found(one)
    } catch (error) {
      setState({ said: `The call didn't load: ${(error as Error).message}` })
    }
  }
  return (
    <form
      className="flex min-w-0 flex-1 flex-wrap items-center gap-2"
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
        className="h-7 min-w-0 flex-1"
      />
      {state.said && (
        <span role="status" className="basis-full text-sm break-words text-muted-foreground">
          {state.said}
        </span>
      )}
    </form>
  )
}

/** Every digit that says something, and at least the cents: a call often costs less than one. */
const amount = (usd: string) => usd && `$${usd.replace(/(\.\d\d\d*?)0+$/, '$1')}`

/** Everything the ledger recorded of one call. */
function CallDetail({ call: c, from, person, close }: { call: Call; from: string; person: string; close(): void }) {
  const gateway = useSignedIn()?.gateway ?? ''
  const curl = (id: string) => `curl -H "Authorization: Bearer $NEXUS_API_KEY" ${gateway}/v1/spend/calls/${encodeURIComponent(id)}`
  const facts: [string, string][] = [
    ['Person', person],
    ['Status', stateOf(c)],
    ['From', from],
    ['Product', [c.product, c.capability].filter(Boolean).join(' › ')],
    ['Model', c.model],
    ['Provider', c.provider],
    ['Paid by', c.fundedBy === 'org' ? 'The organization' : c.fundedBy ? 'Nexus credit' : ''],
    ['Agent session', c.agentSessionId],
    ['Tokens in / out', `${c.inputTokens ?? '–'} / ${c.outputTokens ?? '–'}`],
    ['Total', amount(c.costUsd)],
    ['Reserved before the call', amount(c.reservedUsd)],
    ['Call ID', c.id],
  ]
  const why: [string, string][] = [
    ['Reason', c.why.reason],
    ['Level', c.level],
    ['Limit', amount(c.why.limitUsd)],
    ['Asked to hold', amount(c.why.askedUsd)],
    ['Over by', amount(c.why.overUsd)],
    ['Period', c.why.period],
  ]
  const session = c.agentSessionId
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Call, ${when(c.at)}`}
      footer={
        <>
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
        </>
      }
    >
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
