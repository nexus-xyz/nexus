import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Building2, ChevronDown, Globe, Lock, Users } from 'lucide-react'
import { type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { PersonAvatar } from '@/features/faces'
import { useWeb, Waiting } from '@/features/settings'
import { readerLine, usedFor } from '@/features/share'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Dialog, Icon, Input, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select, Switch, Tabs, TabsContent, TabsList, TabsTrigger } from '@/ui'
import type { Sharing } from '@shared/rest/pages'
import { type Access, type Expiry, type General, expiries, generalName, linkOf, type Member, type MemberKind, planOf, publicLink, readAccess, type Role, ROLE, rolesOf, suggest, whoIs, whoOpens, withMember } from './access'
import { Export, type Exported } from './Export'

/** Who can open one of your pages, and the page as a file. `page.version`: the one on screen. */
export function ShareDialog({ page, close, start = 'share' }: { page: Exported; close(): void; start?: 'share' | 'export' }) {
  // Never from the cache: what it shows is what a change starts from.
  const sharing = useQuery({ queryKey: ['library', 'sharing', page.id], queryFn: () => call('pages.sharing', { id: page.id }), gcTime: 0 })
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title={page.title}>
      <Tabs panels defaultValue={start}>
        <TabsList className="mb-4 flex! *:flex-1">
          <TabsTrigger value="share">Share</TabsTrigger>
          <TabsTrigger value="export">Export</TabsTrigger>
        </TabsList>
        <TabsContent value="share" className="outline-none">
          {sharing.data ? (
            <People page={page} sharing={sharing.data} />
          ) : sharing.error ? (
            <div className="flex flex-col items-start gap-3">
              <p role="alert" className="text-sm text-destructive">
                Couldn't load sharing for this artifact. Nothing was changed. {sharing.error.message}
              </p>
              <Button onClick={() => void sharing.refetch()}>Try again</Button>
            </div>
          ) : (
            <Waiting what="who has access" rows={3} />
          )}
        </TabsContent>
        <TabsContent value="export" className="outline-none">
          <Export page={page} />
        </TabsContent>
      </Tabs>
    </Dialog>
  )
}

function People({ page: { id, version }, sharing }: { page: Exported; sharing: Sharing }) {
  const web = useWeb()
  const client = useQueryClient()
  const { shares, me, org } = sharing
  const [typed, setTyped] = useState('')
  /** What is being saved: it shows at once. */
  const [next, setNext] = useState<Access>()
  const [problem, setProblem] = useState('')
  const access = next ?? readAccess(shares)
  const ends = expiries(sharing)
  const { general, members, pin } = access
  const busy = !!next
  const input = useRef<HTMLInputElement>(null)
  const last = useRef<HTMLElement>(null)
  // A save temporarily disables menu triggers and switches. Restore focus only if it went nowhere.
  useLayoutEffect(() => {
    const el = last.current
    if (!busy && el?.isConnected && (document.activeElement === document.body || document.activeElement === el.closest('[role="dialog"]'))) el.focus()
  }, [busy])
  const link = linkOf(shares)
  const outside = shares.filter(({ audience }) => audience === 'external')
  const known = (email: string) => outside.flatMap(({ readers }) => readers?.people ?? []).find((one) => one.email === email && one.status === 'granted')
  const asking = outside.flatMap(({ id: share, readers }) => (readers?.people ?? []).filter(({ status }) => status === 'requested').map((reader) => ({ share, reader })))
  const open = publicLink(shares)

  const save = async (wanted: Access, expiry: Expiry = ends[0]!.value) => {
    const { create, end, people } = planOf(shares, wanted, expiry)
    setProblem('')
    if (busy || (!create.length && !end.length && !people)) return
    setNext(wanted)
    try {
      await call('pages.setAccess', { id, create, end, people })
    } catch (error) {
      setProblem(`Couldn't change who has access. ${(error as Error).message}`)
    }
    // What the server has now, also when only a part of it went through.
    await client.invalidateQueries({ queryKey: ['library'] })
    setNext(undefined)
  }
  const answer = async (share: string, email: string, word: 'grant' | 'deny') => {
    setProblem('')
    if (busy) return
    setNext(word === 'grant' ? withMember(access, 'external', email, 'view') : access)
    try {
      await call('share.answer', { id: share, email, answer: word })
    } catch (error) {
      setProblem(`Couldn't answer ${email}. ${(error as Error).message}`)
    }
    void client.invalidateQueries({ queryKey: ['share-readers', share] })
    await client.invalidateQueries({ queryKey: ['library'] })
    setNext(undefined)
  }
  const add = (kind: MemberKind, who: string) => {
    input.current?.focus()
    if (kind === 'external' && sharing.blocked.external) return setProblem(sharing.blocked.external)
    setTyped('')
    if (who.toLowerCase() === me.email.toLowerCase() || members.some((one) => one.kind === kind && one.id === who)) return
    void save(withMember(access, kind, who, 'view'))
  }
  const suggestions = suggest(typed, sharing, access)
  const addTyped = () => {
    const names = typed.split(/[,;]/).filter((one) => one.trim())
    let wanted = access
    for (const name of names) {
      const who = whoIs(name, sharing)
      if (!who && names.length === 1 && suggestions.length) return setProblem('Pick a name from the list.')
      if (!who) return setProblem(`No one${org && ` at ${org}`} is named “${name.trim()}”. Type an email address to add someone else.`)
      if (who.kind === 'external' && sharing.blocked.external) return setProblem(sharing.blocked.external)
      if (who.id.toLowerCase() !== me.email.toLowerCase() && !wanted.members.some((one) => one.kind === who.kind && one.id === who.id)) wanted = withMember(wanted, who.kind, who.id, 'view')
    }
    setTyped('')
    void save(wanted)
  }
  const setGeneral = (kind: General | undefined) => void save({ ...access, general: kind && { kind, role: general && rolesOf(kind).includes(general.role) ? general.role : 'view' } })
  const levels: (General | undefined)[] = [undefined, ...(org ? (['org'] as const) : []), 'public']
  const used = (email: string) => {
    const reader = known(email)
    return reader && usedFor({ opens: reader.opens, reports: 0 })
  }
  const nameOf = ({ kind, id: who }: Member) => (kind === 'teams' ? sharing.teams : sharing.people).find((one) => one.id === who)?.label ?? who

  return (
    <div
      className="flex flex-col gap-1"
      aria-busy={busy}
      onFocus={(e) => {
        if (e.currentTarget.contains(e.target)) last.current = e.target
      }}
    >
      <Input
        ref={input}
        aria-label="Add people, teams or emails"
        placeholder={org ? 'Add people, teams or emails' : 'Add people by email'}
        value={typed}
        readOnly={busy}
        onChange={(e) => (setTyped(e.target.value), setProblem(''))}
        onKeyDown={(e) => {
          if (busy || e.key !== 'Enter' || e.nativeEvent.isComposing || !typed.trim()) return
          e.preventDefault()
          addTyped()
        }}
      />
      {suggestions.map(({ kind, id: who, label }) => (
        <button key={`${kind}:${who}`} disabled={busy} type="button" className="transition-state -mx-2 rounded-control px-2 text-left hover:bg-hover active:bg-pressed" onClick={() => add(kind, who)}>
          <Person team={kind === 'teams'} name={label} detail={kind === 'teams' ? 'Team' : who} email={kind === 'teams' ? undefined : who} />
        </button>
      ))}
      {asking.length > 0 && (
        <>
          <h3 className="pt-3 text-xs text-muted-foreground">Requests</h3>
          <ul aria-label="Requests" className="flex flex-col">
            {asking.map(({ share, reader }) => (
              <li key={reader.email}>
                <Person wrap name={reader.email} detail={reader.message ? `“${reader.message}”` : readerLine(reader)} email={reader.email}>
                  <Button size="sm" aria-label={`Approve ${reader.email}`} disabled={busy} onClick={() => void answer(share, reader.email, 'grant')}>
                    Approve
                  </Button>
                  <Button size="sm" variant="ghost" aria-label={`Deny ${reader.email}`} disabled={busy} onClick={() => void answer(share, reader.email, 'deny')}>
                    Deny
                  </Button>
                </Person>
              </li>
            ))}
          </ul>
        </>
      )}
      <h3 className="pt-3 text-xs text-muted-foreground">People with access</h3>
      <ul aria-label="People with access" className="flex flex-col">
        <li>
          <Person name={`${me.name} (you)`} detail={me.email} email={me.email}>
            <span className="px-2 text-sm text-muted-foreground">Owner</span>
          </Person>
        </li>
        {members.map((member) => (
          <li key={`${member.kind}:${member.id}`}>
            <Person team={member.kind === 'teams'} name={nameOf(member)} detail={member.kind === 'teams' ? 'Team' : member.kind === 'external' ? [org && 'External', used(member.id)].filter(Boolean).join(' · ') : member.id} email={member.kind === 'teams' ? undefined : member.id}>
              <RoleMenu who={nameOf(member)} role={member.role} roles={rolesOf(member.kind)} disabled={busy} onPick={(role) => void save(withMember(access, member.kind, member.id, role))} onRemove={() => void save(withMember(access, member.kind, member.id, undefined))} />
            </Person>
          </li>
        ))}
      </ul>
      <h3 className="pt-3 text-xs text-muted-foreground">General access</h3>
      <div className="flex min-h-12 items-center gap-2.5">
        <Round icon={general?.kind === 'org' ? Building2 : general ? Globe : Lock} />
        <div className="flex min-w-0 flex-1 flex-col items-start">
          <Menu>
            <MenuTrigger asChild>
              <Button size="sm" variant="ghost" className="-ml-2 max-w-full" disabled={busy} aria-label={`General access: ${generalName(general?.kind, org)}`}>
                <span className="min-w-0 truncate">{generalName(general?.kind, org)}</span>
                <Icon icon={ChevronDown} size={14} className="text-icon" />
              </Button>
            </MenuTrigger>
            <MenuContent width={260}>
              {levels.map((kind) => {
                const why = kind === 'public' ? sharing.blocked.public : undefined
                return (
                  <MenuCheckItem key={kind ?? 'none'} checked={general?.kind === kind} disabled={!!why} detail={why} onSelect={() => setGeneral(kind)}>
                    {generalName(kind, org)}
                  </MenuCheckItem>
                )
              })}
            </MenuContent>
          </Menu>
          <span className="text-xs text-muted-foreground">{general?.kind === 'org' ? 'Members sign in to open it.' : general ? "No sign-in needed. Search engines don't list it." : 'Only the people above can open it.'}</span>
          {general?.kind === 'public' && open?.readers && <span className="text-xs text-muted-foreground">{usedFor(open.readers)}</span>}
        </div>
        {general && <RoleMenu who={generalName(general.kind, org)} role={general.role} roles={rolesOf(general.kind)} disabled={busy} onPick={(role) => void save({ ...access, general: { ...general, role } })} />}
      </div>
      {(general || members.length > 0) && (
        <div className="mt-3 flex flex-col gap-3 border-t border-border pt-4">
          <label className="flex items-center gap-3">
            <span className="flex min-w-0 flex-1 flex-col text-sm text-foreground">
              Always show the latest version
              <span className="text-xs text-muted-foreground">{pin ? `Viewers see version ${pin}. Editors always see the latest.` : 'Viewers see each new version.'}</span>
            </span>
            <Switch label="Always show the latest version" checked={!pin} disabled={busy} onCheckedChange={(on) => void save({ ...access, pin: on ? undefined : version || sharing.latestVersion })} />
          </label>
          {general?.kind === 'public' && (
            <div className="flex items-center gap-3">
              <span className="flex min-w-0 flex-1 flex-col text-sm text-foreground">
                Link expires
                <span className="text-xs text-muted-foreground">Changing this creates a new link. The old one stops working.</span>
              </span>
              <Select label="Link expires" value={ends[0]!.value} disabled={busy} onValueChange={(value) => void save(access, value)} options={ends} />
            </div>
          )}
        </div>
      )}
      {shares.some(({ readers }) => readers === null) && <p className="pt-2 text-xs text-muted-foreground">Couldn&apos;t load who opened it.</p>}
      {problem && (
        <p role="alert" className="pt-2 text-sm text-destructive">
          {problem}
        </p>
      )}
      <div className="mt-3 flex items-center gap-3 border-t border-border pt-4">
        <span role="status" className="min-w-0 flex-1 text-xs text-muted-foreground">
          {busy ? 'Saving…' : whoOpens(access, org)}
        </span>
        <Button disabled={!link || busy} onClick={() => void navigator.clipboard.writeText(new URL(link, web.url('/')).href).then(() => notify("Link copied. This doesn't change who can open it."))}>
          Copy link
        </Button>
      </div>
    </div>
  )
}

const Round = ({ icon }: { icon: typeof Users }) => (
  <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted">
    <Icon icon={icon} className="text-icon" />
  </span>
)

const Person = ({ name, detail, email, team, wrap, children }: { name: string; detail: string; wrap?: boolean; email?: string; team?: boolean; children?: ReactNode }) => (
  <span className="flex min-h-12 items-center gap-2.5">
    {team ? <Round icon={Users} /> : <PersonAvatar person={email} name={name} size={32} />}
    <span className="flex min-w-0 flex-1 flex-col">
      <span className={cn('text-sm text-foreground', wrap ? 'break-words' : 'truncate')}>{name}</span>
      {detail && <span className={cn('text-xs text-muted-foreground', wrap ? 'break-words' : 'truncate')}>{detail}</span>}
    </span>
    {children}
  </span>
)

function RoleMenu({ who, role, roles, disabled, onPick, onRemove }: { who: string; role: Role; roles: Role[]; disabled: boolean; onPick(role: Role): void; onRemove?(): void }) {
  if (roles.length < 2 && !onRemove) return <span className="px-2 text-sm text-muted-foreground">{ROLE[role]}</span>
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" disabled={disabled} aria-label={`${ROLE[role]}: what ${who} can do`}>
          {ROLE[role]}
          <Icon icon={ChevronDown} size={14} className="text-icon" />
        </Button>
      </MenuTrigger>
      <MenuContent align="end">
        {roles.map((one) => (
          <MenuCheckItem key={one} checked={one === role} detail={one === 'edit' ? 'Can change the page' : 'Can only open it'} onSelect={() => one !== role && onPick(one)}>
            {ROLE[one]}
          </MenuCheckItem>
        ))}
        {onRemove && (
          <>
            <MenuSeparator />
            <MenuItem destructive onSelect={onRemove}>
              Remove access
            </MenuItem>
          </>
        )}
      </MenuContent>
    </Menu>
  )
}
