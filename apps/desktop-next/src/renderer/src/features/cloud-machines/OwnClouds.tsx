import { useQuery, useQueryClient, type UseQueryResult } from '@tanstack/react-query'
import { ExternalLink } from 'lucide-react'
import { useEffect, useState } from 'react'
import { confirm, FormRow, Row, Section, SHARED, useFailure, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { plain } from '@/models/desktop'
import { call } from '@/services/platform'
import { Badge, Button, Input, Spinner } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import type { BoatCloud, CloudScope, DaytonaCloud } from '@shared/rest/ownClouds'
import { BOAT_PAYS, boatAccount, DAYTONA_PAYS, daytonaAccount, daytonaPreparing, daytonaProblem, ownCloudKey, rowShows, sectionShows, SCOPE_FOOT } from './ownCloudWords'

// The clouds of its own that cloud sessions can run on, beside Nexus's cloud, which needs no row. `org`: an admin
// connects the organization's account for everyone. `me`: a person connects their own, which comes first for them.
// A cloud that this Gateway does not offer has no row, and the section goes when no row is left.

/** How long a sign-in at boat.dev is waited for, and how often its answer is read meanwhile. */
const WAIT = 5 * 60_000
const EVERY = 3_000
/** How often the Daytona row reads the image's state while Daytona prepares it. */
const PREPARING_EVERY = 15_000

const readOf = <T,>(query: UseQueryResult<T | null>) => ({ data: query.data, failed: query.data === undefined && query.isError })

export function OwnClouds({ scope }: { scope: CloudScope }) {
  const access = useAccess()
  const may = scope === 'org' ? access.can('org.settings') : access.signedIn
  const client = useQueryClient()
  // A sign-in at boat.dev is under way: its answer is read until it comes, the person cancels, or the wait is over.
  const [waiting, setWaiting] = useState(false)
  useEffect(() => {
    if (!waiting) return
    const over = setTimeout(() => setWaiting(false), WAIT)
    return () => clearTimeout(over)
  }, [waiting])
  const boat = useQuery({ queryKey: ownCloudKey(scope, 'boat'), queryFn: () => call('ownClouds.boat', { scope }), enabled: may, refetchOnWindowFocus: 'always', refetchInterval: waiting ? EVERY : false })
  // While Daytona prepares the Nexus image, the row reads its state again, so it says when sessions can start.
  const daytona = useQuery({
    queryKey: ownCloudKey(scope, 'daytona'),
    queryFn: () => call('ownClouds.daytona', { scope }),
    enabled: may,
    refetchInterval: (query) => (daytonaPreparing(query.state.data) ? PREPARING_EVERY : false),
  })
  // The person approved it at boat.dev: the row says so, and the wait is over.
  const connected = !!boat.data?.connection && !boat.data.broken
  if (waiting && connected) setWaiting(false)
  // "Where machines run" lists the organization's connected clouds: it reads them again when one comes or goes.
  const daytonaConnected = !!daytona.data?.connected
  useEffect(() => {
    if (scope === 'org') void client.invalidateQueries({ queryKey: ['org', 'placement'] })
  }, [client, scope, connected, daytonaConnected])
  if (!may || !sectionShows(readOf(boat), readOf(daytona))) return null
  return (
    <Section title="Your own cloud" anchor="own-cloud" foot={SCOPE_FOOT[scope]}>
      {rowShows(readOf(boat)) && <Boat scope={scope} query={boat} waiting={waiting} wait={() => setWaiting(true)} stop={() => setWaiting(false)} />}
      {rowShows(readOf(daytona)) && <Daytona scope={scope} query={daytona} />}
    </Section>
  )
}

/** Couldn't read the cloud: the row says why, and Try again reads it again. */
function Unread({ name, query }: { name: string; query: UseQueryResult<unknown> }) {
  const reason = query.isError ? plain(query.error).message : undefined
  const failure = useFailure(reason, () => query.refetch())
  if (failure.said) return <span hidden data-said />
  return (
    <Row label={failure.shared ? SHARED : name} lead={failure.shared ? undefined : <ServiceMark id={name} name={name} />} hint={failure.shared ? reason : `Couldn't check. ${reason ?? ''}`.trim()}>
      <Button size="sm" loading={query.isFetching} onClick={failure.retryAll}>
        Try again
      </Button>
    </Row>
  )
}

function Boat({ scope, query, waiting, wait, stop }: { scope: CloudScope; query: UseQueryResult<BoatCloud | null>; waiting: boolean; wait(): void; stop(): void }) {
  const client = useQueryClient()
  const save = useSave()
  const [url, setUrl] = useState('')
  const name = 'boat.dev'
  if (!query.data) return <Unread name={name} query={query} />
  const boat = query.data
  const open = (address: string) => void call('app.openExternal', { url: address }).catch(() => undefined)
  const start = () =>
    void save.save(async () => {
      const { url: address } = await call('ownClouds.connectBoat', { scope })
      setUrl(address)
      open(address)
      wait()
    })
  const lead = <ServiceMark id="boat" name={name} />
  if (waiting)
    return (
      <Row
        label={name}
        lead={lead}
        hint={
          <span role="status" className="flex items-center gap-2">
            <Spinner size={12} />
            Approve access in your browser
          </span>
        }
      >
        <Button size="sm" variant="ghost" onClick={stop}>
          Cancel
        </Button>
        <Button size="sm" icon={ExternalLink} onClick={() => open(url)}>
          Open again
        </Button>
      </Row>
    )
  const account = boatAccount(boat)
  return (
    <Row
      label={name}
      lead={lead}
      hint={
        <>
          {BOAT_PAYS}
          {account && <span className={boat.broken ? 'block text-warning' : 'block'}>{account}</span>}
        </>
      }
    >
      {save.status}
      {boat.connection && !boat.broken && <Badge tone="success">Connected</Badge>}
      {(!boat.connection || boat.broken) && (
        <Button size="sm" disabled={save.busy} onClick={start}>
          {boat.broken ? 'Reconnect' : 'Connect'}
        </Button>
      )}
      {boat.connection && (
        <Button
          size="sm"
          onClick={() =>
            confirm({
              title: `Disconnect ${name}?`,
              body: `Cloud sessions no longer run on ${boat.connection!.orgName}.`,
              action: 'Disconnect',
              danger: true,
              run: async () => {
                await call('ownClouds.disconnectBoat', { scope })
                await client.invalidateQueries({ queryKey: ownCloudKey(scope, 'boat') })
              },
            })
          }
        >
          Disconnect
        </Button>
      )}
    </Row>
  )
}

function Daytona({ scope, query }: { scope: CloudScope; query: UseQueryResult<DaytonaCloud | null> }) {
  const client = useQueryClient()
  const [form, setForm] = useState(false)
  const name = 'Daytona'
  if (!query.data) return <Unread name={name} query={query} />
  const daytona = query.data
  const account = daytonaAccount(daytona)
  return (
    <>
      <Row
        label={name}
        lead={<ServiceMark id="daytona" name={name} />}
        hint={
          <>
            {DAYTONA_PAYS}
            {account && <span className="block">{account}</span>}
          </>
        }
      >
        {daytona.connected ? (
          <>
            <Badge tone="success">Connected</Badge>
            <Button
              size="sm"
              onClick={() =>
                confirm({
                  title: `Disconnect ${name}?`,
                  body: 'Cloud sessions no longer run on this Daytona account.',
                  action: 'Disconnect',
                  danger: true,
                  run: async () => {
                    await call('ownClouds.disconnectDaytona', { scope })
                    await client.invalidateQueries({ queryKey: ownCloudKey(scope, 'daytona') })
                  },
                })
              }
            >
              Disconnect
            </Button>
          </>
        ) : (
          <Button size="sm" aria-expanded={form} onClick={() => setForm(!form)}>
            Connect
          </Button>
        )}
      </Row>
      {form && !daytona.connected && <DaytonaForm scope={scope} done={() => setForm(false)} />}
    </>
  )
}

/**
 * The key of the Daytona project, and optionally the region and an image already in the project. Without an image,
 * Gateway imports Nexus's own. The key is never shown again.
 */
function DaytonaForm({ scope, done }: { scope: CloudScope; done(): void }) {
  const save = useSave(ownCloudKey(scope, 'daytona'))
  const [fields, setFields] = useState({ apiKey: '', image: '', region: '' })
  const [tried, setTried] = useState(false)
  const problem = daytonaProblem(fields)
  const field = (key: keyof typeof fields) => ({ value: fields[key], onChange: (e: { target: { value: string } }) => setFields({ ...fields, [key]: e.target.value }) })
  return (
    <form
      className="pb-3"
      onSubmit={(e) => {
        e.preventDefault()
        setTried(true)
        if (problem) return
        void save.save(() => call('ownClouds.connectDaytona', { ...fields, scope })).then((ok) => ok && done())
      }}
    >
      <FormRow label="API key" hint="From your Daytona project, with permission to create images and sandboxes. Nexus keeps it and never shows it again.">
        {(id) => <Input id={id} type="password" autoComplete="off" {...field('apiKey')} />}
      </FormRow>
      <FormRow label="Region" hint="Optional. Daytona picks one when it is empty.">
        {(id) => <Input id={id} autoComplete="off" {...field('region')} />}
      </FormRow>
      <details className="pb-3">
        <summary className="cursor-pointer pb-2 text-xs text-muted-foreground">Advanced</summary>
        <FormRow label="Image" hint="Optional. An image already in your Daytona project. Empty: Nexus adds its own image to the project.">
          {(id) => <Input id={id} autoComplete="off" {...field('image')} />}
        </FormRow>
      </details>
      {tried && problem && (
        <p role="alert" className="pb-3 text-xs text-destructive">
          {problem}
        </p>
      )}
      <div className="flex items-center gap-3">
        <Button type="submit" variant="primary" size="sm" loading={save.busy}>
          Connect
        </Button>
        {save.status}
      </div>
    </form>
  )
}
