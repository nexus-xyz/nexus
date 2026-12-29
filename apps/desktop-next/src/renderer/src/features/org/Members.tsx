import { BillingManagers } from './Identity'
import { useQuery } from '@tanstack/react-query'
import { MoreHorizontal } from 'lucide-react'
import { useState } from 'react'
import { PersonAvatar } from '@/features/faces'
import { useWatching, useTeam } from '@/features/team'
import { confirm, Loaded, Note, Row, Section, Table, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, IconButton, Input, Menu, MenuContent, MenuItem, MenuTrigger, Select, Tabs, TabsList, TabsTrigger } from '@/ui'
import type { Member } from '@shared/rest/members'
import { usd } from './format'
import { liveOf, passes, type Filter, type Live } from './presence'
import { Invite, NotJoined, PendingInvitations } from './Invitations'
import { openOverlay } from '@/models/overlay'

export function Members() {
  const access = useAccess()
  const watching = useWatching()
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list') })
  const save = useSave(['members'])
  const team = useTeam()
  const [filter, setFilter] = useState<Filter>('all')
  const manage = access.can('members.manage')
  if (access.personal) return <Note>A personal organization is just you. To work with others, create an organization on the web.</Note>

  // Without presence (an older Gateway) the list draws with no live data.
  const liveFor = (userId: string): Live | undefined =>
    team.data && liveOf(team.data.members.find((one) => one.id === userId), userId === access.userId, team.data.showOnline)
  const presence = !team.isError || !!team.data

  return (
    <>
      {!manage && <Note>Only organization admins can change this.</Note>}
      {access.can('members.invite') && <Invite />}
      <Loaded query={members} what="the people">
        {(all) => {
          const count = (by: Filter) => all.filter((m) => passes(by, liveFor(m.userId))).length
          const running = count('running')
          const online = `${count('online')} online`
          return (
            <Section title={`${all.length} ${all.length === 1 ? 'member' : 'members'}${team.data ? ` · ${online}` : ''}`} anchor="people" action={save.status}>
              {team.data && (
                <div className="py-2">
                  <Tabs value={filter} onValueChange={(value) => setFilter(value as Filter)}>
                    <TabsList>
                      <TabsTrigger value="all">Everyone</TabsTrigger>
                      <TabsTrigger value="online">Online {count('online')}</TabsTrigger>
                      {(running > 0 || filter === 'running') && <TabsTrigger value="running">Running agents {running}</TabsTrigger>}
                    </TabsList>
                  </Tabs>
                </div>
              )}
              <Table
                label="People"
                rows={team.data ? all.filter((m) => passes(filter, liveFor(m.userId))) : all}
                rowKey={(m) => m.userId}
                empty={filter === 'running' ? 'No one is running agents right now.' : filter === 'online' ? 'No one is online right now.' : 'No one is here yet.'}
                columns={[
                  {
                    head: 'Person',
                    grow: true,
                    cell: (m) => (
                      <div className="flex items-center gap-2.5">
                        <PersonAvatar person={m.userId} name={m.name || m.email} size={24} />
                        <div className="min-w-0">
                          <div className="truncate" title={m.name || m.email}>{m.name || m.email || 'Someone'}</div>
                          <div className="truncate text-xs text-muted-foreground">
                            {/* A narrow table has no Role column, so that what a person does fits on one line. */}
                            <span className="hidden capitalize @max-xl:inline">{m.role} · </span>
                            {[m.name ? m.email : '', m.userId === access.userId ? 'you' : ''].filter(Boolean).join(' · ')}
                          </div>
                          {presence && (
                            <div className="hidden text-xs whitespace-nowrap @max-xl:block">
                              <Activity live={liveFor(m.userId)} watch={watching && m.userId !== access.userId ? m.userId : undefined} />
                            </div>
                          )}
                        </div>
                      </div>
                    ),
                  },
                  { head: 'Role', wide: true, cell: (m) => <Badge><span className="capitalize">{m.role}</span></Badge> },
                  ...(presence ? [{ head: 'Activity', wide: true, cell: (m: Member) => <Activity live={liveFor(m.userId)} watch={watching && m.userId !== access.userId ? m.userId : undefined} /> }] : []),
                  { head: 'Spent', end: true, cell: (m) => (m.spentUsd === null ? 'None' : usd(m.spentUsd)) },
                  {
                    head: '',
                    cell: (m) => (manage && m.userId !== access.userId ? <Actions member={m} save={save} /> : null),
                  },
                ]}
              />
            </Section>
          )
        }}
      </Loaded>
      {manage && members.data && <NotJoined members={new Set(members.data.map((one) => one.email.toLowerCase()))} />}
      {access.role === 'owner' && members.data && <BillingManagers members={members.data} />}
      {access.can('members.invite') && <PendingInvitations />}
      {access.can('members.invite') && <Domains manage={manage} />}
    </>
  )
}

function Activity({ live, watch }: { live?: Live; watch?: string }) {
  if (!live) return null
  return (
    <span className={`inline-flex flex-wrap items-center gap-1.5 ${live.status === 'active' ? 'text-foreground' : 'text-faint'}`}>
      <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
        {live.running && <span aria-hidden className="size-1.5 rounded-full bg-success" />}
        {live.text}
      </span>
      {watch && live.running && (
        <Button size="sm" onClick={() => openOverlay('team-sessions', { person: watch })}>
          Watch
        </Button>
      )}
    </span>
  )
}

function Actions({ member, save }: { member: Member; save: ReturnType<typeof useSave> }) {
  const access = useAccess()
  const who = member.name || member.email || 'Someone'
  const userId = member.userId
  const editable = member.role !== 'owner'
  return (
    <Menu>
      <MenuTrigger asChild>
        <IconButton size="sm" icon={MoreHorizontal} label={`Actions for ${who}`} tooltip={false} />
      </MenuTrigger>
      <MenuContent align="end">
        {editable && (
          <MenuItem onSelect={() => void save.save(() => call('members.setRole', { userId, role: member.role === 'admin' ? 'member' : 'admin' }), `${who} is now ${member.role === 'admin' ? 'a member' : 'an admin'}.`)}>
            {member.role === 'admin' ? 'Make a member' : 'Make an admin'}
          </MenuItem>
        )}
        {editable && access.can('org.transfer') && (
          <MenuItem onSelect={() => confirm({ title: `Make ${who} the owner?`, body: 'You become an admin. Only the new owner can make you the owner again.', action: 'Make owner', danger: true, run: () => call('members.makeOwner', { userId }).then(() => notify(`${who} now owns the organization; you're an admin.`, { tone: 'success' })) })}>
            Make owner…
          </MenuItem>
        )}
        {editable && (
          <MenuItem destructive onSelect={() => confirm({ title: `Remove ${who}?`, body: 'Their Nexus keys and sign-ins are revoked.', action: 'Remove from organization', danger: true, run: () => call('members.remove', { userId }).then(() => notify(`${who} was removed, and their Nexus tokens revoked.`, { tone: 'success' })) })}>
            Remove from organization…
          </MenuItem>
        )}
      </MenuContent>
    </Menu>
  )
}

const MODES = [
  { value: 'automatic_invitation', label: 'Invited automatically' },
  { value: 'automatic_suggestion', label: 'Can ask to join; an admin approves' },
  { value: 'manual_invitation', label: 'Invitation only' },
]
const modeLabel = (mode: string) => (mode === 'enterprise_sso' ? 'Through SSO' : (MODES.find((m) => m.value === mode)?.label ?? mode))

function Domains({ manage }: { manage: boolean }) {
  const domains = useQuery({ queryKey: ['domains'], queryFn: () => call('members.domains'), retry: false })
  const save = useSave(['domains'])
  const [name, setName] = useState('')
  const [mode, setMode] = useState(MODES[0]!.value)
  return (
    <Section title="Email domains" foot="People with a verified email on one of these can join." anchor="domains" action={save.status}>
      {/not.found|404/i.test(domains.error?.message ?? '') ? (
        <Row label="This Nexus server can't manage email domains here" hint="Use the command line: nexus org domains." />
      ) : <Loaded query={domains} what="email domains">
        {(all) => (
          <>
            {all.map((d) => (
              <Row key={d.id} label={d.domain} hint={[modeLabel(d.mode), d.pending > 0 ? `${d.pending} pending` : ''].filter(Boolean).join(' · ')}>
                {d.verified && <Badge tone="success">Verified</Badge>}
                {manage && (
                  <Button size="sm" onClick={() => confirm({ title: `Remove ${d.domain}?`, body: 'People with an email on this domain can no longer join on their own.', action: 'Remove', danger: true, run: () => call('members.removeDomain', { id: d.id }).then(() => notify(`${d.domain} was removed. People who already joined stay.`, { tone: 'success' })) })}>
                    Remove
                  </Button>
                )}
              </Row>
            ))}
            {all.length === 0 && <Row label="No email domains yet" hint="Add your company's domain. You need a verified email on it, and public ones such as gmail.com don't work." />}
          </>
        )}
      </Loaded>}
      {manage && (
        <form
          className="flex flex-wrap gap-2 py-3"
          onSubmit={(e) => {
            e.preventDefault()
            if (name.trim()) void save.save(() => call('members.addDomain', { domain: name.trim().toLowerCase(), mode }), `Added ${name.trim().toLowerCase()}. People with a verified email there can now join.`).then((ok) => ok && setName(''))
          }}
        >
          <Input aria-label="Domain" placeholder="acme.com" value={name} onChange={(e) => setName(e.target.value)} className="min-w-40 flex-1" />
          <Select label="How people join" value={mode} onValueChange={setMode} options={MODES} />
          <Button type="submit" loading={save.busy} disabled={!name.trim()}>
            Add domain
          </Button>
        </form>
      )}
    </Section>
  )
}
