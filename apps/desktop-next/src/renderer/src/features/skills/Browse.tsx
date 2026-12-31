import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { Loaded, Note, One, PageSearch, Row, Section, useWeb, Waiting } from '@/features/settings'
import { brief } from '@/lib/brief'
import { visible } from '@/lib/visible'
import { navigate, useNavigation } from '@/models/navigation'
import { call, platform } from '@/services/platform'
import { Badge, Button, EmptyState, Select } from '@/ui'
import type { Card } from '@shared/rest/catalog'
import { installs, sections } from './explore'
import { AddServer } from './Servers'
import { AddSetup } from './Setup'
import { AddTheme } from './Theme'

const KINDS = [
  { value: 'all', label: 'All types' },
  { value: 'setup', label: 'Setups' },
  { value: 'mcp', label: 'MCP servers' },
  { value: 'theme', label: 'Themes' },
  { value: 'bot', label: 'Bots' },
]
const KIND_NAME: Record<string, string> = { setup: 'Setup', mcp: 'MCP server', theme: 'Theme', bot: 'Bot' }
const TRUST: Record<string, string> = { nexus: 'Nexus', verified: 'Verified' }

export function Browse() {
  // A link to one kind, such as the one on the page of MCP servers, opens the catalog on it.
  const asked = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const [kind, setKind] = useState(KINDS.some((one) => one.value === asked) ? asked! : 'all')
  const [typed, setTyped] = useState('')
  const [q, setQ] = useState('')
  const [open, setOpen] = useState<Card | null>(null)
  const [refused, setRefused] = useState<string[]>([])
  const probed = useQuery({ queryKey: ['catalog', 'kinds'], queryFn: () => call('catalog.refusedKinds') })
  // A search is sent once typing pauses; Enter sends it at once.
  useEffect(() => {
    const later = setTimeout(() => setQ(typed.trim()), 300)
    return () => clearTimeout(later)
  }, [typed])
  if (open) return <Review card={open} back={() => setOpen(null)} />
  const off = [...refused, ...(probed.data ?? [])]
  return (
    <>
      <form onSubmit={(e) => (e.preventDefault(), setQ(typed.trim()))}>
        <PageSearch
          label="Search the catalog"
          wrap="phone"
          maxLength={100}
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
          trailing={
            <div data-anchor="mcp" className="rounded-md">
              <Select label="Kind" value={kind} onValueChange={setKind} options={KINDS.filter((k) => !off.includes(k.value))} />
            </div>
          }
        />
      </form>
      {kind === 'all' && !q ? (
        <Explore onOpen={setOpen} />
      ) : (
        <Results
          kind={kind === 'all' ? undefined : kind}
          q={q}
          onOpen={setOpen}
          refused={(k) => {
            setRefused((all) => [...all, k])
            setKind('all')
          }}
        />
      )}
    </>
  )
}

const Loading = () => (
  <Waiting what="the catalog" rows={6} />
)

const unavailable = "The catalog isn't available on this Nexus server yet."

function Failed({ why, again }: { why: string; again(): void }) {
  if (why === unavailable) return <EmptyState title={unavailable} />
  return (
    <div role="alert">
      <EmptyState title="Couldn't load the catalog" description={why} action={<Button size="sm" onClick={again}>Try again</Button>} />
    </div>
  )
}

function Explore({ onOpen }: { onOpen(card: Card): void }) {
  const picks = useQuery({ queryKey: ['catalog', 'picks'], queryFn: () => call('catalog.picks') })
  const popular = useQuery({ queryKey: ['catalog', 'installs'], queryFn: () => call('catalog.browse', { sort: 'installs' }) })
  const newest = useQuery({ queryKey: ['catalog', 'recent'], queryFn: () => call('catalog.browse', { sort: 'recent' }) })
  if (picks.isPending || popular.isPending || newest.isPending) return <Loading />
  if (popular.isError && newest.isError) {
    const why = popular.error.message === unavailable ? newest.error.message : popular.error.message
    return <Failed why={why} again={() => (void popular.refetch(), void newest.refetch())} />
  }
  const found = sections(picks.data ?? [], popular.data?.items ?? [], newest.data?.items ?? [])
  if (!found.length) 
    return (
      <EmptyState
        title="Nothing published yet"
        description="Publish a skill of yours, or import your settings and publish them as one setup."
        action={
          platform().has.localEngine && (
            <Button size="sm" onClick={() => navigate('settings', { section: 'bring-setup' })}>
              Import settings
            </Button>
          )
        }
      />
    )
  return found.map((section) => (
    <Section key={section.title} title={section.title}>
      {section.cards.map((card) => (
        <Item key={`${card.handle}/${card.slug}`} card={card} onOpen={onOpen} />
      ))}
    </Section>
  ))
}

function Results({ kind, q, onOpen, refused }: { kind?: string; q: string; onOpen(card: Card): void; refused(kind: string): void }) {
  const pages = useInfiniteQuery({
    queryKey: ['catalog', 'results', kind, q],
    queryFn: ({ pageParam }) => call('catalog.browse', { sort: 'installs', kind, q: q || undefined, cursor: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (last) => last.next || undefined,
  })
  const gone = !!kind && !!pages.data?.pages[0]?.refused
  useEffect(() => {
    if (gone) refused(kind!)
  })
  if (pages.isPending) return <Loading />
  if (!pages.data) return <Failed why={pages.error.message} again={() => void pages.refetch()} />
  const all = pages.data.pages.flatMap((page) => page.items).filter((card, at, list) => list.findIndex((c) => c.handle === card.handle && c.slug === card.slug) === at)
  if (!all.length) return <EmptyState title={q ? `Nothing matches “${q}”` : 'Nothing of this type yet'} description={q ? 'Try fewer words or another type.' : undefined} />
  return (
    <>
      <Section title="Results">
        {all.map((card) => (
          <Item key={`${card.handle}/${card.slug}`} card={card} onOpen={onOpen} />
        ))}
      </Section>
      {pages.isFetchNextPageError && (
        <p role="alert" className="mb-2 text-sm text-destructive">
          {pages.error.message}
        </p>
      )}
      {pages.hasNextPage && (
        <Button loading={pages.isFetchingNextPage} onClick={() => void pages.fetchNextPage()}>
          Show more
        </Button>
      )}
    </>
  )
}

function Item({ card: c, onOpen }: { card: Card; onOpen(card: Card): void }) {
  const hint = [brief(c.summary), [`By ${c.handle}`, c.installs ? installs(c.installs) : ''].filter(Boolean).join(' · '), c.note && `Staff pick: ${visible(c.note)}`].filter(Boolean)
  return (
    <Row
      label={c.title}
      open={() => onOpen(c)}
      hint={
        <>
          {hint.map((line) => (
            <span key={line} className="block">
              {line}
            </span>
          ))}
        </>
      }
    >
      {KIND_NAME[c.kind] && <Badge>{KIND_NAME[c.kind]}</Badge>}
      {TRUST[c.trust] && <Badge tone="info">{TRUST[c.trust]}</Badge>}
    </Row>
  )
}

/** What adding an item does, before it is added. */
function Review({ card, back }: { card: Card; back(): void }) {
  return (
    <One from="Browse" back={back}>
      <Offer handle={card.handle} slug={card.slug} title={card.title} summary={card.summary} />
    </One>
  )
}

/** One item, from Browse or from a link: its head, then what this app can do with it. */
export function Offer({ handle, slug, title, summary = '', referrer }: { handle: string; slug: string; title?: string; summary?: string; referrer?: string }) {
  const web = useWeb()
  // The preview is this account's own: never kept, and read again for each review.
  const preview = useQuery({ queryKey: ['catalog', 'preview', handle, slug], queryFn: () => call('catalog.preview', { handle, slug }), gcTime: 0, staleTime: 0, retry: false, refetchOnWindowFocus: false })
  const [renewed, setRenewed] = useState(false)
  const renew = () => {
    setRenewed(true)
    void preview.refetch()
  }
  const openWeb = (
    <Button size="sm" onClick={() => web.openSite(`/${encodeURIComponent(handle)}/${encodeURIComponent(slug)}`)}>
      Open on the web
    </Button>
  )
  return (
    <Loaded query={preview} what="this item">
      {(item) => (
        <>
          <div className="mb-6 flex flex-wrap items-start gap-3">
            <div className="min-w-0 flex-1 phone:basis-full">
              <h2 className="text-md font-semibold break-words [[data-one]_&]:text-lg">{item.title || title || slug}</h2>
              <p className="text-sm break-words text-muted-foreground">{[`${KIND_NAME[item.kind]} · By ${item.handle} · version ${item.version}`, visible(summary)].filter(Boolean).join('. ')}</p>
            </div>
            {TRUST[item.trust] && <Badge tone="info">{TRUST[item.trust]}</Badge>}
            {openWeb}
          </div>
          {renewed && (
            <p role="alert" className="mb-3 text-sm text-destructive">
              Review the updated item and enter any values again before adding it.
            </p>
          )}
          {item.kind === 'setup' && <AddSetup key={item.revision} item={item} referrer={referrer} renew={renew} />}
          {item.kind === 'mcp' && <AddServer key={item.revision} item={item} referrer={referrer} renew={renew} />}
          {item.kind === 'theme' && <AddTheme key={item.revision} item={item} referrer={referrer} renew={renew} />}
          {item.kind === 'bot' && <Note>Bots are added from their page on the web.</Note>}
        </>
      )}
    </Loaded>
  )
}
