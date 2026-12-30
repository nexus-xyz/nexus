import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { Copy, Download } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { Loaded, Note, Row, Section, Table } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, SearchField, Select, Sheet } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import type { AuditEvent } from '@shared/rest/audit'
import { AREAS, changes, kindText, RANGES, SCOPES, SESSIONS_AREA, surfaceText, targetName, eventText } from './auditText'
import { when } from './format'

export function Audit() {
  const access = useAccess()
  const [since, setSince] = useState('30d')
  const [area, setArea] = useState('all')
  const [team, setTeam] = useState('all')
  const [typed, setTyped] = useState('')
  const [actor, setActor] = useState('')
  useEffect(() => {
    const later = setTimeout(() => setActor(typed.trim()), 300)
    return () => clearTimeout(later)
  }, [typed])
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const filters = useMemo(() => ({
    since: since === 'all' ? undefined : since,
    action: area === 'all' ? undefined : area,
    team: team === 'all' ? undefined : team,
    actor: actor || undefined,
  }), [since, area, team, actor])
  const events = useInfiniteQuery({
    queryKey: ['audit', filters],
    queryFn: ({ pageParam }) => call('audit.list', { ...filters, cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.nextCursor || undefined,
  })
  const [csv, setCsv] = useState<{ busy?: boolean; filters?: typeof filters; said?: string; failed?: boolean }>({})
  // A result belongs to the filters used for that download, even if it finishes later.
  const said = csv.filters === filters && csv.said
  const download = async () => {
    setCsv({ busy: true })
    try {
      const text = await call('audit.csv', filters)
      const day = new Date().toISOString().slice(0, 10)
      const saved = await call('app.saveText', { name: `nexus-audit-${access.orgSlug}-${day}.csv`, text })
      const rows = Math.max(0, text.split(/\r?\n/).filter(Boolean).length - 1)
      setCsv({ filters, said: saved ? `Saved ${rows} change${rows === 1 ? '' : 's'}, the oldest included.` : '' })
    } catch (error) {
      setCsv({ filters, failed: true, said: `The CSV didn't download: ${(error as Error).message}` })
    }
  }
  const scope = events.data?.pages[0]?.scope
  return (
    <>
      <div className="mb-6 flex flex-wrap items-center gap-2">
        <Select label="Time range" value={since} onValueChange={setSince} options={RANGES} />
        <Select label="Type of change" value={area} onValueChange={setArea} options={access.features.agentSessionAudit ? [...AREAS, SESSIONS_AREA] : AREAS} />
        {!!teams.data?.length && <Select label="Team" value={team} onValueChange={setTeam} options={[{ value: 'all', label: 'Any team' }, ...teams.data.map((t) => ({ value: t.slug, label: t.name }))]} />}
        <SearchField aria-label="Person's email" placeholder="Person's email" value={typed} onChange={(e) => setTyped(e.target.value)} className="min-w-36 flex-1" />
      </div>
      <div role="status">{said && !csv.failed && <Note>{said}</Note>}</div>
      {said && csv.failed && <Note tone="danger"><span role="alert">{said}</span></Note>}
      <Loaded query={events} what="the log">
        {(data) => {
          const all = data.pages.flatMap((p) => p.events)
          return (
            <>
              <Section title={`${all.length} event${all.length === 1 ? '' : 's'}${events.hasNextPage ? ' so far' : ''}`} foot={scope && scope !== 'all' ? (SCOPES[scope] ?? 'The changes you made.') : undefined} anchor="events"
                action={
                  access.can('audit.export') && (
                    <Button size="sm" icon={Download} loading={csv.busy} onClick={() => void download()}>
                      Download CSV
                    </Button>
                  )
                }
              >
                {all.map((event) => (
                  <Event key={event.id} event={event} />
                ))}
                {all.length === 0 && <Row label="No changes for these filters" />}
              </Section>
              {events.isFetchNextPageError && (
                <p role="alert" className="mb-2 text-sm text-destructive">
                  Couldn&apos;t load older events: {events.error.message}
                </p>
              )}
              {events.hasNextPage && (
                <Button loading={events.isFetchingNextPage} onClick={() => void events.fetchNextPage()}>
                  Show older
                </Button>
              )}
            </>
          )
        }}
      </Loaded>
    </>
  )
}

function Event({ event }: { event: AuditEvent }) {
  const [open, setOpen] = useState(false)
  const [meta, setMeta] = useState(false)
  const changed = changes(event)
  const kind = kindText(event.actorKind)
  const who = kind ? `${event.actor} (${kind})` : event.actor
  return (
    <>
      <Row label={event.action.startsWith('github.') ? <span className="flex items-center gap-2"><ServiceGlyph id="github" name="GitHub" size="size-4" />{eventText(event.action)}</span> : eventText(event.action)} hint={[when(event.at), who, targetName(event), surfaceText(event.surface)].filter(Boolean).join(' · ')} open={() => setOpen(true)} />
      <Sheet open={open} onOpenChange={setOpen} title={eventText(event.action)} description={[when(event.at), who].join(' · ')}>
        <Section title="What changed">
          <Table
            label="Changed fields"
            columns={[
              { head: 'Field', cell: (c) => c.field },
              { head: 'Before', cell: (c) => <span className="selectable inline-block min-w-24 break-words whitespace-normal">{c.before ?? 'not set'}</span> },
              { head: 'After', grow: true, cell: (c) => <span className="selectable inline-block min-w-24 break-words whitespace-normal">{c.after ?? 'not set'}</span> },
            ]}
            rows={changed}
            rowKey={(c) => c.field}
            empty="No field changed."
          />
        </Section>
        <Section>
          {targetName(event) && <Row label="On">{fact(targetName(event))}</Row>}
          {surfaceText(event.surface) && <Row label="From">{fact(surfaceText(event.surface))}</Row>}
          {event.requestId && <Row label="Request id">{fact(event.requestId)}</Row>}
        </Section>
        <div className="flex gap-2">
          <Button size="sm" icon={Copy} onClick={() => void navigator.clipboard.writeText(JSON.stringify(event.raw, null, 2)).then(() => notify('Copied'))}>
            Copy as JSON
          </Button>
          {event.metadata && (
            <Button size="sm" variant="ghost" aria-expanded={meta} onClick={() => setMeta(!meta)}>
              {meta ? 'Hide metadata' : 'Metadata'}
            </Button>
          )}
        </div>
        {meta && <pre className="selectable mt-3 max-h-60 overflow-auto rounded-control bg-sunk p-3 font-hint text-xs shadow-sunk">{JSON.stringify(event.metadata, null, 2)}</pre>}
      </Sheet>
    </>
  )
}
const fact = (text: string) => <span className="selectable text-sm break-all text-muted-foreground">{text}</span>
