import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Plus } from 'lucide-react'
import { useState } from 'react'
import { flushSync } from 'react-dom'
import { confirm, FormRow, Loaded, Note, One, Row, Section, Table, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate, useRoute } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Input, Select, Skeleton, Switch } from '@/ui'
import type { PendingPerson, Team, TeamChanges, TeamDetail, TeamMember } from '@shared/rest/teams'
import { usd } from './format'
import { Scope } from './Policy'
import { addedText, badLevel, badSlug, defaultTeamLabel, memberFacts, pendingTeams, roleLabel, slugOf, spendLabel, subtree } from './teamWords'

const kindOf = (level: string) => level.charAt(0).toUpperCase() + level.slice(1)
const day = (at: string) => (at ? new Date(at).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '')
const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`
const done = (text: string) => notify(text, { tone: 'success' })

export function Teams() {
  const access = useAccess()
  const teams = useQuery({ queryKey: ['teams'], queryFn: () => call('teams.tree') })
  // The address names the team that is open, so a link and a reload open it too.
  const { row } = useRoute().params as { row?: string }
  const open = row?.startsWith('team:') ? row.slice(5) : null
  const setOpen = (slug: string | null) => navigate('settings', slug ? { section: 'teams', row: `team:${slug}` } : { section: 'teams' })
  const [creating, setCreating] = useState(false)
  const manage = access.can('teams.manage')
  if (access.personal) return <Note>A personal organization is just you, so it has no teams. Create an organization on the web to work with others.</Note>
  if (creating)
    return (
      <One from="Teams" back={() => setCreating(false)} title="New team">
        <Create
          teams={teams.data ?? []}
          made={(slug) => {
            setCreating(false)
            setOpen(slug)
          }}
        />
      </One>
    )
  if (open) return <Team key={open} slug={open} teams={teams.data ?? []} manage={manage} open={setOpen} />
  return (
    <>
      <Loaded query={teams} what="the teams">
        {(all) => (
          <>
            <Section
              title="Teams"
              foot={all.length ? 'Spend counts toward the team set on a call, or the person\'s default team.' : undefined}
              anchor="teams"
              action={
                manage && (
                  <Button size="sm" icon={Plus} onClick={() => setCreating(true)}>
                    New team
                  </Button>
                )
              }
            >
              {all.map((team) => {
                const under = subtree(all, team.slug).size - 1
                return (
                  <Row
                    key={team.slug}
                    label={<span style={{ paddingLeft: team.depth * 16 }}>{team.name}</span>}
                    hint={
                      <span style={{ paddingLeft: team.depth * 16 }}>
                        {[kindOf(team.level), `${count(team.members, 'member', 'members')}${team.pending ? `, ${team.pending} invited` : ''}`, under ? `${count(under, 'team', 'teams')} inside` : '', team.leads.length ? `led by ${team.leads.join(', ')}` : ''].filter(Boolean).join(' · ')}
                      </span>
                    }
                    open={() => setOpen(team.slug)}
                  />
                )
              })}
              {all.length === 0 && <Row label="No teams yet" hint={manage ? 'Create the first one.' : 'An owner or admin of your organization creates them.'} />}
            </Section>
            {manage && <Waiting teams={all} />}
          </>
        )}
      </Loaded>
    </>
  )
}

/** People added to teams before they joined, one row for each. */
function Waiting({ teams }: { teams: Team[] }) {
  const pending = useQuery({ queryKey: ['teams', 'pending'], queryFn: () => call('teams.pending') })
  return (
    <Section title="Pending" foot="They join these teams when they join the organization." anchor="pending">
      <Loaded query={pending} what="pending invitations">
        {(all) => {
          const people = [...new Set(all.map((p) => p.email))].sort().map((email) => ({ email, entries: all.filter((p) => p.email === email) }))
          return (
            <>
              {people.map(({ email, entries }) => (
                <Row key={email} label={email} hint={describe(entries, teams)}>
                  <Button size="sm" aria-label={`Cancel invite of ${email}`} onClick={() => confirm({ title: `Cancel ${email} in every team?`, action: 'Cancel in every team', cancel: 'Keep invite', danger: true, run: () => call('teams.cancelPending', { email }).then(() => done(`Cancelled ${email}.`)) })}>
                    Cancel invite
                  </Button>
                </Row>
              ))}
              {people.length === 0 && <Row label="No one pending" />}
              <Row label="Invite people to the organization" open={() => navigate('settings', { section: 'members' })} />
            </>
          )
        }}
      </Loaded>
    </Section>
  )
}

const describe = (entries: PendingPerson[], teams: readonly Team[]) => [pendingTeams(entries, teams), entries[0]?.createdAt ? `added ${day(entries[0].createdAt)}` : ''].filter(Boolean).join(' · ')

function Create({ teams, made }: { teams: Team[]; made(slug: string): void }) {
  const save = useSave(['teams'])
  const [name, setName] = useState('')
  const [typed, setTyped] = useState('')
  const [level, setLevel] = useState('')
  const [description, setDescription] = useState('')
  const [parent, setParent] = useState('top')
  const [invalid, setInvalid] = useState('')
  const slug = typed.trim() || slugOf(name)
  const kind = level.trim().toLowerCase()
  return (
    <Section anchor="create-team">
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const wrong = !name.trim() && !slug ? 'Name the team.' : badSlug(slug) || badLevel(kind)
          setInvalid(wrong)
          if (wrong) return
          const named = name.trim() || slug
          void save
            .save(() => call('teams.create', { name: named, slug, level: kind || undefined, description: description.trim() || undefined, parent: parent === 'top' ? undefined : parent }), `Created ${named}. Add its leads and members from its page.`)
            .then((ok) => {
              if (ok) made(slug)
            })
        }}
      >
        <FormRow label="Name">{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</FormRow>
        <FormRow label="Short name" hint="Used in links and commands.">
          {(id) => <Input id={id} value={typed} placeholder={slugOf(name)} onChange={(e) => setTyped(e.target.value)} />}
        </FormRow>
        <FormRow label="Kind">
          {(id) => <Input id={id} placeholder="Team or department" value={level} maxLength={32} onChange={(e) => setLevel(e.target.value)} />}
        </FormRow>
        <FormRow label="What the team works on">{(id) => <Input id={id} value={description} onChange={(e) => setDescription(e.target.value)} />}</FormRow>
        <div className="flex flex-wrap items-center gap-3 py-3">
          <Select label="Parent team" value={parent} onValueChange={setParent} options={[{ value: 'top', label: 'Top level' }, ...teams.map((t) => ({ value: t.slug, label: `Inside ${t.name}` }))]} />
          <span role="alert" className="flex-1 text-sm text-destructive">
            {invalid}
          </span>
          {save.status}
          <Button type="submit" variant="primary" disabled={!slug} loading={save.busy}>
            Create team
          </Button>
        </div>
      </form>
    </Section>
  )
}

function Team({ slug, teams, manage, open }: { slug: string; teams: Team[]; manage: boolean; open(slug: string | null): void }) {
  const team = useQuery({ queryKey: ['teams', slug], queryFn: () => call('teams.get', { slug }) })
  const above = team.data?.path.filter((step) => step.slug !== slug).at(-1)
  return (
    <One from={above?.name ?? 'Teams'} back={() => open(above?.slug ?? null)} title={team.data?.name} hint={team.data && ([kindOf(team.data.level), team.data.description].filter(Boolean).join(' · ') || undefined)}>
      <Loaded query={team} what="this team">
        {(data) => <Detail team={data} teams={teams} manage={manage} open={open} />}
      </Loaded>
    </One>
  )
}

function Detail({ team, teams, manage, open }: { team: TeamDetail; teams: Team[]; manage: boolean; open(slug: string | null): void }) {
  const access = useAccess()
  const save = useSave(['teams'])
  const spend = useQuery({ queryKey: ['teams', team.slug, 'spend'], queryFn: () => call('teams.spend', { slug: team.slug }), retry: false })
  const denied = (spend.error as { status?: number } | null)?.status === 403
  const totals = spend.isSuccess ? spend.data : undefined
  const makeDefault = () => void save.save(() => call('teams.setDefault', { slug: team.slug }), `${team.name} is now your default team.`)
  const part = team.myRole === 'lead' ? 'You lead this team.' : team.myRole ? "You're a member." : "You're not in this team."
  const standing = team.isDefault ? 'Your default team. What you spend counts here.' : team.myRole ? 'Not your default team.' : manage ? 'You can still edit it because you manage teams.' : ''
  return (
    <>
      <Section action={save.status}>
        <Row label={part} hint={standing}>
          {team.myRole && !team.isDefault && (
            <Button size="sm" onClick={makeDefault}>
              Make my default
            </Button>
          )}
        </Row>
        <Row
          label={count(team.members.length, 'member', 'members')}
          hint={[team.pending.length ? `${team.pending.length} invited, not joined yet` : '', team.children.length ? `${count(team.children.length, 'team', 'teams')} inside it` : '', team.createdAt ? `Created ${day(team.createdAt)}` : ''].filter(Boolean).join(' · ')}
        />
        <Row
          label="Spent, last 30 days"
          hint={totals ? `${count(totals.calls, 'call', 'calls')}${team.children.length ? ', with the teams inside it' : ''}` : denied ? 'Only its members and admins see this.' : spend.isError ? "Couldn't load spending." : undefined}
        >
          {spend.isPending && <span role="status" aria-label="Loading spending" className="w-16"><Skeleton /></span>}
          {spend.isError && !denied && <Button size="sm" onClick={() => void spend.refetch()}>Try again</Button>}
          {totals && <span className="text-sm tabular-nums">{totals.spentUsd == null ? '–' : usd(totals.spentUsd)}</span>}
          {access.can('spend.read_all') && (
            <Button size="sm" onClick={() => navigate('settings', { section: 'usage', row: `team:${team.slug}` })}>
              Usage by person
            </Button>
          )}
        </Row>
      </Section>
      {team.children.length > 0 && (
        <Section title="Teams inside it" anchor="child-teams">
          {team.children.map((child) => (
            <Row
              key={child.slug}
              label={child.name}
              hint={[kindOf(child.level), `${count(child.members, 'member', 'members')}${child.pending ? `, ${child.pending} invited` : ''}`, child.childCount ? `${count(child.childCount, 'team', 'teams')} inside` : ''].filter(Boolean).join(' · ')}
              open={() => open(child.slug)}
            />
          ))}
        </Section>
      )}
      <Members team={team} manage={manage} userId={access.userId} spent={totals?.people} />
      {manage && <Add team={team} />}
      <Scope team={team.slug} />
      {manage && <Settings key={team.slug} team={team} teams={teams} open={open} />}
    </>
  )
}

function Members({ team, manage, userId, spent }: { team: TeamDetail; manage: boolean; userId: string; spent?: Record<string, number> }) {
  const client = useQueryClient()
  const after = (text: string) => async () => {
    done(text)
    await client.invalidateQueries({ queryKey: ['teams'] })
  }
  type Person = { key: string; member?: TeamMember; waiting?: PendingPerson }
  const rows: Person[] = [...team.members.map((member) => ({ key: member.userId, member })), ...team.pending.map((waiting) => ({ key: waiting.id, waiting }))]
  return (
    <Section title="Members" anchor="members">
      <Table
        label="Members of the team"
        rows={rows}
        rowKey={(row) => row.key}
        empty={manage ? 'No one in this team yet. Add people from your organization below.' : 'No one in this team yet. An owner or admin adds people.'}
        columns={[
          {
            head: 'Person',
            grow: true,
            cell: ({ member, waiting }) => (
              <>
                {member ? (
                  <>
                    <div>
                      {member.name || member.email || 'Someone'}
                      {member.userId === userId && ' (you)'}
                    </div>
                    {member.name && <div className="text-xs text-muted-foreground">{member.email}</div>}
                  </>
                ) : (
                  <>
                    <div>{waiting!.email}</div>
                    <div className="text-xs text-muted-foreground">Pending until they join</div>
                  </>
                )}
                {/* A narrow card has no room for more columns: what they say goes under the name. */}
                <span className="hidden flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground @max-3xl:flex">
                  {memberFacts({
                    lead: (member ?? waiting)!.lead,
                    pending: !member,
                    isDefault: member?.isDefault ?? false,
                    home: waiting?.home ?? false,
                    spentUsd: member ? spent?.[member.userId] : undefined,
                  }).map((fact) => (
                    <span key={fact.key} className="min-w-0">
                      {fact.key === 'role' ? (
                        <>
                          <span className="sr-only">{fact.label}: </span>
                          <Badge tone={(member ?? waiting)!.lead ? 'info' : 'neutral'}>{fact.value}</Badge>
                        </>
                      ) : (
                        `${fact.label}: ${fact.value}`
                      )}
                    </span>
                  ))}
                </span>
              </>
            ),
          },
          { head: 'Role', wide: 'very', cell: ({ member, waiting }) => <Badge tone={(member ?? waiting)!.lead ? 'info' : 'neutral'}>{roleLabel((member ?? waiting)!.lead)}</Badge> },
          { head: 'Spent, 30 days', wide: 'very', end: true, cell: ({ member }) => spendLabel(member ? spent?.[member.userId] : undefined) },
          { head: 'Default team', wide: 'very', cell: ({ member, waiting }) => defaultTeamLabel(!member, member?.isDefault ?? false, waiting?.home ?? false) },
          {
            head: '',
            cell: ({ member, waiting }) => (
              <span className="flex justify-end gap-2 max-sm:flex-col max-sm:items-end">
                {manage && member && (
                  <Button size="sm" aria-label={`Remove ${member.name || member.email}`} onClick={() => confirm({ title: `Remove from ${team.name}?`, body: 'They stay in the organization.', action: 'Remove from team', danger: true, run: () => call('teams.removeMember', { slug: team.slug, userId: member.userId }).then(after(`Removed ${member.email || member.userId} from ${team.name}.`)) })}>
                    Remove
                  </Button>
                )}
                {manage && waiting && (
                  <Button size="sm" aria-label={`Cancel invite of ${waiting.email}`} onClick={() => confirm({ title: `Cancel ${waiting.email} in ${team.name}?`, action: 'Cancel invite', cancel: 'Keep invite', danger: true, run: () => call('teams.cancelPending', { id: waiting.id }).then(after(`Cancelled ${waiting.email} in ${team.name}.`)) })}>
                    Cancel invite
                  </Button>
                )}
              </span>
            ),
          },
        ]}
      />
    </Section>
  )
}

function Add({ team }: { team: TeamDetail }) {
  const save = useSave(['teams'])
  const people = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const [email, setEmail] = useState('')
  const [role, setRole] = useState<'member' | 'lead'>('member')
  const [home, setHome] = useState(false)
  const [said, setSaid] = useState('')
  const typed = email.trim().toLowerCase()
  return (
    <Section title="Add a person" anchor="add-member">
      <form
        onSubmit={(e) => {
          e.preventDefault()
          setSaid('')
          const known = people.data?.find((p) => p.email.toLowerCase() === typed)
          void save
            .save(async () => {
              const added = await call('teams.addMember', { slug: team.slug, ...(known ? { userId: known.userId } : { email: typed }), role, ...(home && { home }) })
              setSaid(addedText(added, team.name))
            })
            .then((ok) => {
              if (!ok) return
              setEmail('')
              setHome(false)
            })
        }}
      >
        <div className="flex flex-wrap gap-2 py-3">
          <Input aria-label="Email of the person" placeholder="person@company.com" type="email" value={email} onChange={(e) => setEmail(e.target.value)} className="min-w-52 flex-1" />
          <Select label="Role in the team" value={role} onValueChange={(v) => setRole(v as 'member' | 'lead')} options={[{ value: 'member', label: 'Member' }, { value: 'lead', label: 'Lead' }]} className="min-w-28!" />
          <Button type="submit" disabled={!typed.includes('@')} loading={save.busy}>
            Add to team
          </Button>
        </div>
        <Row label="Make this their default team" hint="Leave off to keep the default team they have.">
          <Switch label="Make this their default team" checked={home} onCheckedChange={setHome} />
        </Row>
        <div role="status" className="text-sm text-muted-foreground">
          {said && <p className="py-2">{said}</p>}
          {save.error && <p className="py-2 text-destructive">They weren't added. {save.error}</p>}
        </div>
      </form>
    </Section>
  )
}

function Settings({ team, teams, open }: { team: TeamDetail; teams: Team[]; open(slug: string | null): void }) {
  const save = useSave(['teams'])
  const [name, setName] = useState(team.name)
  const [slug, setSlug] = useState(team.slug)
  const [level, setLevel] = useState(team.level)
  const [description, setDescription] = useState(team.description)
  const [parent, setParent] = useState(team.parent || 'top')
  const [invalid, setInvalid] = useState('')
  const blocked = subtree(teams, team.slug)
  const inside = team.children.length

  const changes: TeamChanges = {}
  const kind = level.trim().toLowerCase()
  const above = parent === 'top' ? '' : parent
  if (name.trim() && name.trim() !== team.name) changes.name = name.trim()
  if (slug.trim() !== team.slug) changes.slug = slug.trim()
  if (description.trim() !== team.description) changes.description = description.trim() || null
  if (kind !== team.level) changes.level = kind || null
  if (above !== team.parent) changes.parent = above || null

  const submit = () => {
    const wrong = (changes.slug !== undefined && badSlug(changes.slug)) || badLevel(kind)
    setInvalid(wrong || '')
    if (wrong) return
    void save.save(async () => {
      const saved = await call('teams.update', { slug: team.slug, changes })
      // Now, not at the next paint: the refetch that follows would ask for the old slug.
      if (saved.slug !== team.slug) flushSync(() => open(saved.slug))
    })
  }

  return (
    <Section title="Team settings" anchor="team-settings">
      <form
        className="divide-y divide-border"
        onSubmit={(event) => {
          event.preventDefault()
          if (!save.busy && Object.keys(changes).length) submit()
        }}
      >
        <FormRow label="Name">{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</FormRow>
        <FormRow label="Short name">{(id) => <Input id={id} value={slug} onChange={(e) => setSlug(e.target.value)} />}</FormRow>
        <FormRow label="Kind">{(id) => <Input id={id} value={level} maxLength={32} onChange={(e) => setLevel(e.target.value)} />}</FormRow>
        <FormRow label="Description">{(id) => <Input id={id} value={description} onChange={(e) => setDescription(e.target.value)} />}</FormRow>
        <Row label="Parent team" hint="Moving a team keeps its history.">
          <Select label="Parent team" value={parent} onValueChange={setParent} options={[{ value: 'top', label: 'Top level' }, ...teams.filter((t) => !blocked.has(t.slug)).map((t) => ({ value: t.slug, label: t.name }))]} />
        </Row>
        <div className="flex flex-wrap items-center justify-end gap-3 py-3">
          <span role="alert" className="text-sm text-destructive">
            {invalid}
          </span>
          {save.status}
          <Button variant="primary" disabled={!Object.keys(changes).length} loading={save.busy} type="submit">
            Save changes
          </Button>
        </div>
      </form>
      <Row label="Delete team" hint={inside ? `Also deletes ${count(inside, 'child team', 'child teams')} inside it, and removes everyone from these teams. Past spend stays in Usage.` : 'This also removes everyone from the team. Past spend stays in Usage.'}>
        <Button
          size="sm"
          onClick={() =>
            confirm({
              title: `Delete ${team.name}?`,
              action: inside ? `Delete ${team.slug} and the teams under it` : 'Delete team',
              danger: true,
              run: async () => {
                await call('teams.delete', { slug: team.slug, cascade: inside > 0 })
                // Now, not at the next paint: the refetch that follows would ask for the deleted team.
                flushSync(() => open(null))
                done(`Deleted ${team.name}. Its past spend is still shown in Usage.`)
              },
            })
          }
        >
          Delete team
        </Button>
      </Row>
    </Section>
  )
}
