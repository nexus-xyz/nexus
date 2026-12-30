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
import { splitRequests } from './connectorWords'

/** One read of what members asked for, shared by the two parts that show it. */
export function useConnectorRequests() {
  const requests = useRequests()
  // Who asked and for which team are names: a row waits for them, so it never shows an id first.
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false })
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const catalog = useCatalog()
  return { requests, members, teams, catalog }
}

export type ConnectorRequestsRead = ReturnType<typeof useConnectorRequests>

function ready({ requests, members, teams, catalog }: ConnectorRequestsRead) {
  if (!requests.data?.length || members.isPending || teams.isPending || catalog.isPending) return
  return { ...splitRequests(requests.data), members: members.data ?? [], teams: teams.data ?? [], catalog: catalog.data ?? [] }
}

/** Whether the open requests section stands above the list: open requests, or the error that they did not load. */
export function showsOpenRequests(read: ConnectorRequestsRead) {
  if (read.requests.isError && !read.requests.data) return true
  return !!ready(read)?.open.length
}

/** What members asked for, for those who decide. Nothing shows while nobody asked. */
export function ConnectorRequestsOpen({ read }: { read: ConnectorRequestsRead }) {
  if (read.requests.isError && !read.requests.data) return (
    <Section title="Requests">
      <Row label="The connector requests could not be loaded" hint="Refresh to try again." />
    </Section>
  )
  const data = ready(read)
  if (!data?.open.length) return null
  return (
    <Section title={`Requests · ${data.open.length}`} anchor="requests">
      {data.open.map((one) => (
        <Request key={one.id} request={one} members={data.members} teams={data.teams} catalog={data.catalog} />
      ))}
    </Section>
  )
}

/** What was decided, at the foot of the page. */
export function ConnectorRequestsDecided({ read }: { read: ConnectorRequestsRead }) {
  const data = ready(read)
  if (!data?.decided.length) return null
  return (
    <Section title="Decided requests">
      {data.decided.map((one) => (
        <Request key={one.id} request={one} members={data.members} teams={data.teams} catalog={data.catalog} />
      ))}
    </Section>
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
