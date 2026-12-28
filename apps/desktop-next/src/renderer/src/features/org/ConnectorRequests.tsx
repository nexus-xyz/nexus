import { useQuery } from '@tanstack/react-query'
import { Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import type { ConnectorRequest, Connector } from '@shared/rest/connections'
import type { Member } from '@shared/rest/members'
import { scopeOf, useRequests } from './ConnectorAsk'
import { useCatalog } from './Connections'
import { day, when } from './format'

/** What members asked for, for those who decide. Nothing shows while nobody asked. */
export function ConnectorRequests() {
  const requests = useRequests()
  // Who asked and for which team are names: a row waits for them, so it never shows an id first.
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const catalog = useCatalog()
  if (requests.isError && !requests.data) return (
    <Section title="Requests">
      <Row label="The connector requests could not be loaded" hint="Refresh to try again." />
    </Section>
  )
  if (!requests.data?.length || members.isPending || teams.isPending || catalog.isPending) return null
  const held = requests.data.filter((one) => one.state === 'held')
  const decided = requests.data.filter((one) => one.state !== 'held')
  return (
    <>
      {held.length > 0 && (
        <Section title={`Requests · ${held.length}`} anchor="requests">
          {held.map((one) => (
            <Request key={one.id} request={one} members={members.data ?? []} teams={teams.data ?? []} catalog={catalog.data ?? []} />
          ))}
        </Section>
      )}
      {decided.length > 0 && (
        <Section title="Decided requests">
          {decided.map((one) => (
            <Request key={one.id} request={one} members={members.data ?? []} teams={teams.data ?? []} catalog={catalog.data ?? []} />
          ))}
        </Section>
      )}
    </>
  )
}

function Request({ request, members, teams, catalog }: { request: ConnectorRequest; members: Member[]; teams: { slug: string; name: string }[]; catalog: Connector[] }) {
  const access = useAccess()
  const { save, status, busy } = useSave(['connections'])
  const person = (id: string) => members.find((one) => one.userId === id)?.name || id
  const name = catalog.find((one) => one.id === request.connector)?.name ?? request.connector
  const scope = scopeOf(request.team, access.orgName, teams)
  const decide = (approve: boolean) => void save(() => call('connections.decide', { id: request.id, approve }), approve ? `${name} is on for ${scope}.` : `Declined the request for ${name}.`)
  return (
    <Row
      lead={<ServiceMark id={request.connector} name={name} />}
      label={`${name} · for ${scope}`}
      hint={
        <>
          {person(request.requestedBy)} asked {day(request.requestedAt)}.{request.note && <span className="block">“{request.note}”</span>}
          {request.state !== 'held' && request.decidedBy && (
            <span className="block">
              {request.state === 'approved' ? 'Approved' : 'Declined'} by {person(request.decidedBy)} {when(request.decidedAt)}.
            </span>
          )}
        </>
      }
    >
      {request.state === 'held' ? (
        <>
          {status}
          <Button size="sm" variant="primary" disabled={busy} onClick={() => decide(true)}>
            Approve for {scope}
          </Button>
          <Button size="sm" disabled={busy} aria-label={`Decline the request for ${name}`} onClick={() => decide(false)}>
            Decline
          </Button>
        </>
      ) : (
        <Badge>{request.state === 'approved' ? 'Approved' : 'Declined'}</Badge>
      )}
    </Row>
  )
}
