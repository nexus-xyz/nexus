import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Waiting } from '@/features/settings'
import { plainError } from '@/lib/errorWords'
import type { OverlayProps } from '@/models/registry'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Badge, Button, FieldLabel, Select, Sheet, Textarea } from '@/ui'
import { CodeLines } from '@/ui/CodeBlock'
import type { PageQuery, Rows } from '@shared/rest/pageData'
import { queriesKey, useQueries } from './api'
import { lastRead, nameOf, takes, timesFor, usual, wordsOf } from './words'

/** The live data of a page. Its owner approves and changes the queries; a reader sees which there are. */
export function PageData({ id, title, close }: OverlayProps<'page-data'>) {
  const queries = useQueries(id)
  const all = queries.data
  return (
    <Sheet open onOpenChange={(open) => !open && close()} title="Data" className="w-[min(520px,calc(100vw-16px))]">
      {queries.isPending ? (
        <Waiting what="the data" rows={3} />
      ) : queries.error && !all ? (
        <div className="flex flex-col items-start gap-3">
          <p role="alert" className="text-sm text-destructive">
            Couldn't load the data. {queries.error.message}
          </p>
          <Button onClick={() => void queries.refetch()}>Try again</Button>
        </div>
      ) : !all?.queries.length ? (
        <p className="text-sm text-muted-foreground">{title} has no live data.</p>
      ) : (
        <ul className="flex flex-col divide-y divide-border">
          {all.queries.map((query) => (
            <li key={query.name} className="py-4 first:pt-0 last:pb-0">
              {all.owner ? <Own page={id} query={query} /> : <Row query={query} />}
            </li>
          ))}
        </ul>
      )}
    </Sheet>
  )
}

const Row = ({ query }: { query: PageQuery }) => (
  <div className="flex items-baseline justify-between gap-3 text-sm">
    <span className="min-w-0 truncate font-medium text-foreground">{query.name}</span>
    <span className="shrink-0 text-xs text-muted-foreground">{lastRead(query, now())}</span>
  </div>
)

type Doing = 'save' | 'refresh' | 'rows' | 'remove'

function Own({ page, query }: { page: string; query: PageQuery }) {
  const client = useQueryClient()
  const [doing, setDoing] = useState<Doing>()
  const [problem, setProblem] = useState<string>()
  const [rows, setRows] = useState<Rows>()
  const [edit, setEdit] = useState<{ statement: string; refreshSeconds: number }>()
  const [removing, setRemoving] = useState(false)
  const again = () => client.invalidateQueries({ queryKey: queriesKey(page) })
  const run = (refresh?: true) => call('pageCalls.run', { id: page, name: query.name, values: usual(query.params), refresh })
  const act = async (what: Doing, work: () => Promise<void>) => {
    setDoing(what)
    setProblem(undefined)
    try {
      await work()
    } catch (error) {
      setProblem(plainError((error as Error).message).words)
    }
    setDoing(undefined)
    void again()
  }
  const save = () =>
    act('save', async () => {
      await call('pageData.save', { id: page, query: { ...query, ...edit } })
      setEdit(undefined)
      // Every open copy of the page hears of the new rows.
      setRows(await run(true))
    })
  const remove = () => act('remove', () => call('pageData.remove', { id: page, name: query.name }))
  const last = lastRead(query, now())

  return (
    <section aria-label={query.name} className="flex flex-col gap-2.5 text-sm">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <h3 className="max-w-full truncate font-medium text-foreground">{query.name}</h3>
        {query.waits && <Badge tone="warning">Needs approval</Badge>}
        <span className="ml-auto max-w-full truncate max-sm:ml-0 text-xs text-muted-foreground" title={query.account}>
          {nameOf(query.connector)} · {query.account}
        </span>
      </div>
      {query.reason && <p className="text-muted-foreground">{query.reason}</p>}
      {edit ? (
        <>
          <Textarea aria-label={`SQL of ${query.name}`} className="min-h-32 font-mono text-xs" spellCheck={false} value={edit.statement} onChange={(event) => setEdit({ ...edit, statement: event.target.value })} />
          <FieldLabel label="Refresh">
            <Select label="Refresh" value={String(edit.refreshSeconds)} onValueChange={(value) => setEdit({ ...edit, refreshSeconds: Number(value) })} options={timesFor(edit.refreshSeconds)} />
          </FieldLabel>
        </>
      ) : (
        <pre className="selectable max-h-60 overflow-auto rounded-sm border border-border bg-well px-3 py-2 font-mono text-xs whitespace-pre-wrap">
          <CodeLines text={query.statement ?? ''} language="sql" />
        </pre>
      )}
      {query.params.length > 0 && <p className="text-xs text-muted-foreground">{query.params.length === 1 ? 'Parameter' : 'Parameters'}: {query.params.map(takes).join(', ')}</p>}
      {last && <p className="text-xs text-muted-foreground">{last}</p>}
      {(problem || query.failed) && (
        <p role={problem ? 'alert' : undefined} className="text-destructive">
          {problem ?? `The last refresh failed: ${query.failed}`}
        </p>
      )}
      {rows && !edit && <Table rows={rows} />}
      {removing && <p className="text-foreground">The artifact shows no data for {query.name} from then on.</p>}
      <div className="flex flex-wrap items-center gap-2">
        {removing ? (
          <>
            <Button size="sm" autoFocus onClick={() => setRemoving(false)}>
              Cancel
            </Button>
            <Button size="sm" variant="danger" loading={doing === 'remove'} onClick={() => void remove()}>
              Remove query
            </Button>
          </>
        ) : edit ? (
          <>
            <Button size="sm" onClick={() => setEdit(undefined)}>
              Cancel
            </Button>
            <Button size="sm" variant="primary" loading={doing === 'save'} disabled={!edit.statement.trim()} onClick={() => void save()}>
              {query.waits ? 'Save and approve' : 'Save'}
            </Button>
          </>
        ) : (
          <>
            {query.waits ? (
              <Button size="sm" variant="primary" loading={doing === 'save'} disabled={!!doing} onClick={() => void save()}>
                Approve
              </Button>
            ) : (
              <>
                <Button size="sm" loading={doing === 'refresh'} disabled={!!doing} onClick={() => void act('refresh', async () => setRows(await run(true)))}>
                  Refresh now
                </Button>
                <Button size="sm" loading={doing === 'rows'} disabled={!!doing} onClick={() => (rows ? setRows(undefined) : void act('rows', async () => setRows(await run())))}>
                  {rows ? 'Hide rows' : 'Show rows'}
                </Button>
              </>
            )}
            <Button size="sm" disabled={!!doing} onClick={() => setEdit({ statement: query.statement ?? '', refreshSeconds: query.refreshSeconds })}>
              Edit
            </Button>
            <Button size="sm" variant="ghost" disabled={!!doing} onClick={() => setRemoving(true)}>
              Remove…
            </Button>
          </>
        )}
      </div>
    </section>
  )
}

/** Enough to see that it is the right data. */
const FIRST = 5

const Table = ({ rows: { columns, rows, truncated } }: { rows: Rows }) => (
  <figure className="flex flex-col gap-1.5">
    <div className="overflow-x-auto rounded-sm border border-border">
      <table className="w-full text-xs">
        <thead className="border-b border-border text-left text-muted-foreground">
          <tr>
            {columns.map(({ name }) => (
              <th key={name} scope="col" className="px-2.5 py-1.5 font-medium whitespace-nowrap">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.slice(0, FIRST).map((row, at) => (
            <tr key={at}>
              {row.map((cell, column) => (
                <td key={column} className="selectable max-w-60 truncate px-2.5 py-1 text-foreground tabular-nums">
                  {wordsOf(cell)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
    <figcaption className="text-xs text-muted-foreground">{[rows.length > FIRST ? `The first ${FIRST} of ${rows.length} rows` : rows.length === 1 ? '1 row' : `${rows.length} rows`, truncated && 'there are more than Nexus reads'].filter(Boolean).join(' · ')}</figcaption>
  </figure>
)
