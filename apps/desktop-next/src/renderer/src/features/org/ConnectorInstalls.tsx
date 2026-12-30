import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { actionName } from '@/features/connector-actions'
import { confirm, Row, Section, useSave, useWeb } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Checkbox, Select } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import type { Grants, Vendor } from '@shared/rest/integrations'
import { useCatalog } from './Connections'

export function WorkspaceInstalls({ vendor, anchor }: { vendor: Vendor; anchor: string }) {
  const title = vendor === 'slack' ? 'Slack' : 'Linear bots'
  const web = useWeb()
  const cache = useQueryClient()
  const queryKey = ['integrations', vendor]
  const query = useQuery({ queryKey, queryFn: () => call('integrations.list', { vendor }), refetchOnWindowFocus: 'always' })
  const start = useSave()
  return (
    <Section title={title} anchor={anchor} action={query.data && <Button size="sm" loading={start.busy} onClick={() => void start.save(async () => {
      const url = await call('integrations.start', { vendor })
      web.openUrl(url)
    })}>Connect</Button>} foot={start.error && "Couldn't start the installation. Try again."}>
      {!query.data && <Reading what="workspaces" query={query} />}
      {query.data?.length === 0 && <Row label="No workspaces connected" />}
      {query.data?.map(({ id, name, pending }) => (
        <Row key={id} lead={<ServiceMark id={vendor} name={vendor} />} label={name || title} hint={pending ? 'Finish confirmation in the install tab.' : 'Connected'}>
          <Button size="sm" onClick={() => confirm({
            title: `Disconnect ${name || title}?`, body: 'Everyone in the organization will lose this connection.', action: 'Disconnect', danger: true,
            run: async () => {
              await call('integrations.remove', { vendor, id })
              await cache.invalidateQueries({ queryKey })
            },
          })}>Disconnect</Button>
        </Row>
      ))}
    </Section>
  )
}

const queryKey = ['integrations', 'grants']
export function AutomationGrants() {
  const query = useQuery({ queryKey, queryFn: () => call('integrations.grants') })
  return (
    <Section title="Bots and automations" anchor="grants">
      {query.data ? <Choices data={query.data} /> : <Reading what="permissions" query={query} />}
    </Section>
  )
}

/** These reads can return null when the service does not answer. */
function Reading({ what, query }: { what: string; query: { isPending: boolean; isFetching: boolean; refetch(): Promise<unknown> } }) {
  if (query.isPending) return <Row label={`Loading ${what}…`} />
  return (
    <Row label={`Couldn't load the ${what}`}>
      <Button size="sm" loading={query.isFetching} onClick={() => void query.refetch()}>Try again</Button>
    </Row>
  )
}

function Choices({ data }: { data: Grants }) {
  const [picked, setPicked] = useState('')
  const [source, setSource] = useState('')
  const connectors = Object.keys(data.available).filter((key) => data.available[key]!.length)
  const catalog = useCatalog().data
  const module = data.modules.find(({ id }) => id === picked) ?? data.modules[0]
  const connector = connectors.includes(source) ? source : connectors[0]
  if (!module || !connector) return <Row label="No automations to configure" />
  const before = data.held.filter((one) => one.module === module.id && one.connector === connector).map((one) => one.action)
  const nameOf = (id: string) => catalog?.find((one) => one.id === id)?.name ?? id
  return (
    <>
      <Row label="Automation"><Select label="Automation" value={module.id} options={data.modules.map(({ id, name }) => ({ value: id, label: name }))} onValueChange={setPicked} /></Row>
      <Row label="Connector"><Select label="Connector" value={connector} options={connectors.map((id) => ({ value: id, label: nameOf(id) }))} onValueChange={setSource} /></Row>
      <Permissions key={`${module.id}:${connector}`} module={module} connector={connector} name={nameOf(connector)} before={before} available={data.available[connector]!} />
    </>
  )
}

function Permissions({ module, connector, name, before, available }: { module: Grants['modules'][number]; connector: string; name: string; before: string[]; available: string[] }) {
  const cache = useQueryClient()
  return (
    <>
      {available.map((action) => {
        const on = before.includes(action)
        const label = actionName(connector, action)
        return (
          <Row key={action} label={label}>
            <Checkbox label={label} checked={on} onCheckedChange={() => confirm({
              title: `${on ? 'Stop allowing' : 'Allow'} this for ${module.name}?`, body: `${label}. This changes access to ${name} for the whole organization.`,
              action: on ? 'Remove access' : 'Allow',
              run: async () => {
                const actions = on ? before.filter((one) => one !== action) : [...before, action]
                try { await call('integrations.change', { module: module.id, connector, before, actions }) }
                finally { await cache.invalidateQueries({ queryKey }) }
              },
            })} />
          </Row>
        )
      })}
    </>
  )
}
