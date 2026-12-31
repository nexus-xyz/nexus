import { ArrowLeft, ArrowUpRight, UserRound, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { PersonAvatar } from '@/features/faces'
import { cn } from '@/lib/cn'
import { useSignedIn } from '@/models/account'
import { navigate, replaceRoute, showRoute, useNavigation, useRoute } from '@/models/navigation'
import type { SettingsSection } from '@/models/registry'
import { Icon, IconButton, Keys, ListHead, ListRow, SearchField } from '@/ui'
import { type Hit, leaves, type Place, prepare, search as searchIn, shown, startOver, usePages } from './pages'
import type { Scope } from './rows'
import { ScopePill } from './ScopePill'
import { useWeb } from './web'

/** Back to the view the person was in before Settings. */
function leave() {
  const before = useNavigation.getState().back.findLast((one) => one.name !== 'settings')
  if (before) showRoute(before)
  else navigate('home')
}

/** The settings' own list, where the sidebar shows the sessions elsewhere. */
export function SettingsNav() {
  const route = useRoute()
  const asked = route.name === 'settings' ? (route.params as { section?: string; row?: string }) : {}
  const { access, places, scope: wanted, place: here } = usePages(asked.section, asked.row)
  const web = useWeb()
  const account = useSignedIn()
  const [query, setQuery] = useState('')
  const [at, setAt] = useState(0)
  const field = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLElement>(null)

  const go = (section: string, row?: string) => (asked.section ? replaceRoute : navigate)('settings', row ? { section, row } : { section })

  /** The open page was asked for again: what is open on it closes, also when the address names it. */
  const again = () => {
    startOver()
    if (asked.section && asked.row) replaceRoute('settings', { section: asked.section })
  }

  // What is found by name (connectors, agents) is loaded when the search is used for the first time.
  const searching = query.trim() !== ''
  const [, setLoaded] = useState(false)
  const asks = useRef({ places, access })
  useEffect(() => void (asks.current = { places, access }))
  useEffect(() => {
    if (searching) void prepare(asks.current.places, asks.current.access).then(() => setLoaded((was) => !was))
  }, [searching])
  const hits = searchIn(places, access, query)
  // The list stays, so that the next one is a click away if this was not it.
  const pick = (hit: Hit) => {
    setAt(hits.indexOf(hit))
    if ('path' in hit.to) web.open(hit.to.path)
    else go(hit.to.section, hit.to.row)
  }
  const clear = () => {
    setQuery('')
    setAt(0)
    field.current?.focus()
  }

  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const typing = event.target instanceof HTMLElement && /^(INPUT|TEXTAREA)$/.test(event.target.tagName)
      // A dialog, a menu and a box with something to clear take Escape first.
      // A notice on screen takes Escape before the dialog under it and leaves it to the window: an open dialog still keeps
      // the person in Settings.
      if (event.key === 'Escape' && !event.defaultPrevented && !typing && !document.querySelector('[role="dialog"]')) return leave()
      if ((event.key === '/' && !typing) || ((event.metaKey || event.ctrlKey) && event.key === 'f')) {
        event.preventDefault()
        field.current?.focus()
        field.current?.select()
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])

  // In a low window the page that is open may be further down the list.
  useEffect(() => {
    // Not returned: the newest engines give a promise here, and React would call it to clean up.
    void list.current?.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' })
    // `personal`: the other organization has another list.
  }, [here?.row.id, access.personal])

  // One scope at a time. With an account of one's own, or nothing of an organization to see, there is one list.
  const org = places.filter(({ row }) => row.scope === 'org')
  const both = !access.personal && org.length > 0
  const scope: Scope = both ? wanted : 'you'
  const mine = both ? places.filter(({ row }) => row.scope === scope) : places
  const [me, ...rest] = scope === 'you' ? mine : [undefined, ...mine]
  const groups: { name: string; rows: Place[] }[] = []
  for (const place of rest) {
    const name = place!.row.group ?? (both || place!.row.scope === 'you' ? '' : 'Your account')
    const last = groups.at(-1)
    if (last?.name === name) last.rows.push(place!)
    else groups.push({ name, rows: [place!] })
  }
  const change = (to: Scope) => {
    const first = places.find(({ row }) => row.scope === to && row.id !== 'account')
    const was = shown.get(to)
    const back = was && places.some(({ row, pages, under }) => row.scope === to && [...pages, ...under].some(({ id }) => id === was))
    if (first) go(back ? was : first.pages[0]!.id)
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="shrink-0 px-2 pt-0.5 pb-2">
        <ListRow icon={ArrowLeft} label="Back to app" onClick={leave} trailing={<Keys quiet caps={['Esc']} />} />
      </div>
      <SearchField
        ref={field}
        // A letter typed anywhere on the page searches (app/typing.ts).
        data-letters
        className="mx-2 mb-2 shrink-0"
        trailing={query ? <IconButton size="sm" icon={X} label="Clear the search" className="-mr-[7px]" onClick={clear} /> : <Keys quiet caps={['/']} />}
        aria-label="Search settings"
        placeholder="Search settings"
        value={query}
        onChange={(e) => {
          setQuery(e.target.value)
          setAt(0)
        }}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault()
            if (query) setQuery('')
            else leave()
          } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault()
            setAt((now) => Math.max(0, Math.min(hits.length - 1, now + (e.key === 'ArrowDown' ? 1 : -1))))
          } else if (e.key === 'Enter' && hits[at]) {
            // Else it also presses what has the keyboard on the page that opens.
            e.preventDefault()
            pick(hits[at])
          }
        }}
      />
      {!query.trim() && <ScopePill scope={access.known ? scope : wanted} onChange={change} name={access.orgName} personal={access.personal} has={both || (!access.known && wanted === 'org')} />}
      <nav
        ref={list}
        aria-label="Settings"
        className="scroll-y scroll-edges flex min-h-0 flex-1 scroll-py-10 flex-col px-2 pb-2 [--foot:8px]"
        onKeyDown={(e) => {
          if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return
          const rows = [...e.currentTarget.querySelectorAll<HTMLButtonElement>('button')]
          const now = rows.indexOf(document.activeElement as HTMLButtonElement)
          const next = e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1 : now + (e.key === 'ArrowDown' ? 1 : -1)
          e.preventDefault()
          rows[Math.max(0, Math.min(rows.length - 1, next))]?.focus()
        }}
      >
        {query.trim() ? (
          <>
            <p role="status" className="sr-only">
              {hits.length === 1 ? '1 result' : `${hits.length} results`}
            </p>
            {hits.map((hit, i) => (
              <button ref={i === at ? (row) => row?.scrollIntoView({ block: 'nearest' }) : undefined} key={hit.key} type="button" onClick={() => pick(hit)} className={cn('transition-state flex min-h-10 shrink-0 flex-col justify-center rounded-control px-2 text-left hover:bg-hover', i === at && 'bg-selected')}>
                <span className="flex w-full items-center gap-1 text-sm text-foreground">
                  <span className="truncate" title={hit.label}>{hit.label}</span>
                  {('path' in hit.to || leaves(hit.to.section)) && <Icon icon={ArrowUpRight} size={15} className="shrink-0 text-faint" />}
                </span>
                {hit.where && <span className="w-full truncate text-xs text-faint" title={hit.where}>{hit.where}</span>}
              </button>
            ))}
            {hits.length === 0 && <p className="px-2 py-1.5 text-sm text-muted-foreground">Nothing found for “{query.trim()}”.</p>}
          </>
        ) : (
          <>
            {me && (
              <ListRow
                aria-label={[account ? (account.userName ?? account.email) : 'Not signed in', account?.userName && account.email, 'Account'].filter(Boolean).join(', ')}
                selected={here === me}
                onClick={() => go(me.pages[0]!.id)}
                lead={account ? <PersonAvatar person={account.user} name={account.userName ?? account.email} size={32} /> : <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-icon"><Icon icon={UserRound} size={16} /></span>}
                label={
                  <span className="flex flex-col">
                    <span className="truncate text-sm font-medium text-foreground">{account ? (account.userName ?? account.email) : 'Not signed in'}</span>{' '}
                    <span className="truncate text-xs text-faint">{account?.userName ? account.email : 'Account'}</span>
                  </span>
                }
                className="mb-1 h-11! shrink-0 gap-2.5!"
              />
            )}
            {groups.map(({ name, rows }, i) => (
              <section key={`${name}${i}`} aria-label={name || undefined} className="mb-1.5 flex shrink-0 flex-col gap-px">
                {name && <ListHead>{name}</ListHead>}
                {rows.map((place) => (
                  <NavPlace key={place.row.id} place={place} selected={here === place} signedIn={access.signedIn} onClick={() => (here === place && document.querySelector('[data-view]:not([inert]) [data-one]') ? again() : go(place.pages[0]!.id))} />
                ))}
              </section>
            ))}
          </>
        )}
      </nav>
    </div>
  )
}

function NavPlace({ place: { row, label, pages }, selected, signedIn, onClick }: { place: Place; selected: boolean; signedIn: boolean; onClick(): void }) {
  const locked = !signedIn && pages.every((one) => one.account)
  const signs = pages.filter((one) => one.useSign)
  return (
    <ListRow
      icon={row.icon}
      label={label}
      selected={selected}
      onClick={onClick}
      className={cn('text-sm!', signs.length ? 'h-auto! min-h-7.5 py-1 [&>.fade-end]:whitespace-normal!' : 'h-7.5!', locked && !selected && 'text-muted-foreground')}
      trailing={locked ? <span className="shrink-0 text-xs text-faint">Sign in</span> : signs.map((one) => <Sign key={one.id} use={one.useSign!} />)}
    />
  )
}

/** What matters now about a page, in a word. */
function Sign({ use: useSign }: { use: NonNullable<SettingsSection['useSign']> }) {
  const said = useSign()
  return (
    said && (
      <span className="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground">
        <span aria-hidden className="size-1.5 rounded-full bg-waiting" />
        {said}
      </span>
    )
  )
}
