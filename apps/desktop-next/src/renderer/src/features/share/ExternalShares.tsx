import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { confirm, Loaded, PageSearch, Row, Section, Table } from '@/features/settings'
import { dayOf } from '@/lib/format'
import { replaceRoute, useRoute } from '@/models/navigation'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Badge, Button, Checkbox, Select } from '@/ui'
import type { OutsideFilters, OutsideShare } from '@shared/rest/share'

const ANY = 'any'
const AUDIENCES = [{ value: ANY, label: 'Any access' }, { value: 'external', label: 'Specific people' }, { value: 'public', label: 'Anyone with the link' }]
const STATES = [{ value: 'active', label: 'Shared' }, { value: 'revoked', label: 'Turned off' }, { value: 'all', label: 'Shared or turned off' }]
const given = (value: string) => (value === ANY ? undefined : value)
const links = (n: number) => (n === 1 ? '1 link' : `${n} links`)

/** Everything the organization shares outside it: who opens it, who asks to and what was reported. For owners and admins. */
export function ExternalShares() {
  const client = useQueryClient()
  const [typed, setTyped] = useState('')
  const [words, setWords] = useState('')
  const [audience, setAudience] = useState(ANY)
  const [status, setStatus] = useState('active')
  const [author, setAuthor] = useState(ANY)
  const [team, setTeam] = useState(ANY)
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set())
  useEffect(() => {
    const later = setTimeout(() => setWords(typed.trim()), 300)
    return () => clearTimeout(later)
  }, [typed])
  // The Inbox names the one that was reported. Once: closing it must not bring it back.
  const route = useRoute()
  const asked = route.name === 'settings' ? (route.params as { row?: string }).row : undefined
  useEffect(() => {
    if (!asked?.startsWith('art_')) return
    openOverlay('share-outside', { id: asked })
    replaceRoute('settings', { section: 'external-shares' })
  }, [asked])

  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const filters: OutsideFilters = { audience: given(audience) as OutsideFilters['audience'], status: status as OutsideFilters['status'], author: given(author), team: given(team), q: words || undefined }
  const shares = useInfiniteQuery({
    queryKey: ['external-shares', filters],
    queryFn: ({ pageParam }) => call('share.outside', { ...filters, cursor: pageParam || undefined }),
    initialPageParam: '',
    placeholderData: keepPreviousData,
    getNextPageParam: (last) => last.next || undefined,
  })
  // A search also has a short wait before the request starts.
  const updating = typed.trim() !== words || shares.isPlaceholderData || shares.isRefetching
  const rows = shares.data?.pages.flatMap((page) => page.shares) ?? []
  const working = rows.filter(({ active }) => active)
  // Only what is on the page is ended: a filter may have taken a picked one away.
  const chosen = working.filter(({ id }) => picked.has(id)).map(({ id }) => id)
  const pick = (ids: readonly string[], on: boolean) => setPicked((was) => new Set(on ? [...was, ...ids] : [...was].filter((id) => !ids.includes(id))))
  const stop = () =>
    confirm({
      title: chosen.length === 1 ? 'Stop sharing 1 link?' : `Stop sharing ${chosen.length} links?`,
      body: chosen.length === 1 ? 'It stops working at once for everyone outside.' : 'They stop working at once for everyone outside.',
      action: 'Stop sharing',
      danger: true,
      run: async () => {
        try {
          const { ended } = await call('share.endAll', { ids: chosen })
          notify(ended === chosen.length ? `Turned off ${links(ended)}.` : `Turned off ${links(ended)}. The rest were off already.`, { tone: 'success' })
          setPicked(new Set())
        } finally {
          await Promise.all([['external-shares'], ['library'], ['share-readers']].map((queryKey) => client.invalidateQueries({ queryKey })))
        }
      },
    })
  const narrowed = words || [audience, author, team].some((one) => one !== ANY) || status !== 'active'
  const teamName = (slug: string) => teams.data?.find((one) => one.slug === slug)?.name ?? slug

  return (
    <div className="@container">
      <PageSearch label="Search titles" value={typed} onChange={(e) => setTyped(e.target.value)} />
      <div className="mb-5 grid grid-cols-4 gap-2 @max-[640px]:grid-cols-2 @max-[320px]:grid-cols-1">
        <Select className="w-full min-w-0!" label="Access" value={audience} onValueChange={setAudience} options={AUDIENCES} />
        <Select className="w-full min-w-0!" label="Status" value={status} onValueChange={setStatus} options={STATES} />
        {!!members.data?.length && <Select className="w-full min-w-0!" label="Shared by" value={author} onValueChange={setAuthor} options={[{ value: ANY, label: 'Anyone' }, ...members.data.filter(({ email }) => email).map((one) => ({ value: one.email, label: one.name || one.email }))]} />}
        {!!teams.data?.length && <Select className="w-full min-w-0!" label="Team" value={team} onValueChange={setTeam} options={[{ value: ANY, label: 'Any team' }, ...teams.data.map((one) => ({ value: one.slug, label: one.name }))]} />}
      </div>
      <Loaded query={shares} what="what is shared outside">
        {(data) => {
          const { named, public: open } = data.pages[0]!
          const count = named + open > 0 ? `${links(named + open)}: ${named} for specific people, ${open} for anyone with the link` : undefined
          return (
            <fieldset className="min-w-0" disabled={updating}>
              <Section
                title="Shared outside"
                hint={updating ? <><span role="status">Updating…</span> {count}</> : count}
                action={
                  chosen.length > 0 && (
                    <Button size="sm" variant="danger" onClick={stop}>
                      Stop sharing {chosen.length}
                    </Button>
                  )
                }
              >
                {rows.length === 0 ? (
                  <Row label={narrowed ? 'Nothing matches these filters' : 'Nothing is shared outside your organization'} />
                ) : (
                  <Table
                    label="Shared outside"
                    rows={rows}
                    rowKey={({ id }) => id}
                    empty=""
                    columns={[
                      { head: '', cell: (one) => <Checkbox label={`Select ${one.title}`} disabled={!one.active} checked={picked.has(one.id) && one.active} onCheckedChange={(on) => pick([one.id], on)} /> },
                      { head: 'Title', grow: true, cell: (one) => <Title share={one} team={one.team && teamName(one.team)} /> },
                      { head: 'Access', wide: true, cell: (one) => <span className="block max-w-44 truncate">{opensTo(one)}</span> },
                      { head: 'Opened', end: true, cell: (one) => one.opens },
                      { head: 'Expires', wide: true, cell: (one) => (one.expiresAt ? dayOf(one.expiresAt) : 'Never') },
                    ]}
                  />
                )}
              </Section>
              <div className="flex flex-wrap items-center gap-2">
                {working.length > 1 && (
                  <Button size="sm" variant="ghost" onClick={() => pick(working.map(({ id }) => id), chosen.length < working.length)}>
                    {chosen.length < working.length ? `Select all ${working.length}` : 'Clear selection'}
                  </Button>
                )}
                {shares.hasNextPage && (
                  <Button size="sm" loading={shares.isFetchingNextPage} onClick={() => void shares.fetchNextPage()}>
                    Show more
                  </Button>
                )}
              </div>
              {shares.isFetchNextPageError && (
                <p role="alert" className="mt-2 text-sm text-destructive">
                  Couldn&apos;t load more. {shares.error.message}
                </p>
              )}
            </fieldset>
          )
        }}
      </Loaded>
    </div>
  )
}

const opensTo = ({ public: open, people }: OutsideShare) => (open ? 'Anyone with the link' : people.length === 1 ? people[0] : `${people.length} people`)

function Title({ share, team }: { share: OutsideShare; team: string }) {
  const { id, title, by, at, active, requests, reports, code } = share
  return (
    <span className="flex flex-col items-start gap-0.5 py-0.5">
      <button type="button" className="focus-ring max-w-full truncate rounded-xs text-left hover:underline" title={title} onClick={() => openOverlay('share-outside', { id, title })}>
        {title}
      </button>
      <span className="text-xs text-muted-foreground">{[by, team, dayOf(at), code && 'Source references'].filter(Boolean).join(' · ')}</span>
      <span className="text-xs text-muted-foreground @xl:hidden">
        {opensTo(share)}{share.expiresAt && ` · Expires ${dayOf(share.expiresAt)}`}
      </span>
      {(reports > 0 || requests > 0 || !active) && (
        <span className="mt-0.5 flex flex-wrap gap-1.5">
          {!active && <Badge>Turned off</Badge>}
          {reports > 0 && <Badge tone="danger">{reports === 1 ? 'Reported once' : `Reported ${reports} times`}</Badge>}
          {requests > 0 && <Badge>{requests === 1 ? '1 request' : `${requests} requests`}</Badge>}
        </span>
      )}
    </span>
  )
}
