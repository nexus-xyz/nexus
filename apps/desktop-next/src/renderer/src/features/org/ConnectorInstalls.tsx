import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Row, Section, useSave, useWeb } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Checkbox, Select } from '@/ui'
import type { Grants, Vendor } from '@shared/rest/integrations'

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
      {!query.data && <Row label={query.isPending ? 'Loading workspaces…' : 'Workspace connections are unavailable'} />}
      {query.data?.length === 0 && <Row label="No workspaces connected" />}
      {query.data?.map(({ id, name, pending }) => (
        <Row key={id} label={name || title} hint={pending ? 'Finish confirmation in the install tab.' : 'Connected'}>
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
  const { data, isPending } = useQuery({ queryKey, queryFn: () => call('integrations.grants') })
  return (
    <Section title="Bots and automations">
      {data ? <Choices data={data} /> : <Row label={isPending ? 'Loading permissions…' : 'Permissions are unavailable'} />}
    </Section>
  )
}

function Choices({ data }: { data: Grants }) {
  const [picked, setPicked] = useState('')
  const [source, setSource] = useState('')
  const connectors = Object.keys(data.available).filter((key) => data.available[key]!.length)
  const module = data.modules.includes(picked) ? picked : data.modules[0]
  const connector = connectors.includes(source) ? source : connectors[0]
  if (!module || !connector) return <Row label="No automations to configure" />
  const before = data.held.filter((one) => one.module === module && one.connector === connector).map((one) => one.action)
  const options = (values: string[]) => values.map((value) => ({ value, label: value }))
  return (
    <>
      <Row label="Automation"><Select label="Automation" value={module} options={options(data.modules)} onValueChange={setPicked} /></Row>
      <Row label="Connector"><Select label="Connector" value={connector} options={options(connectors)} onValueChange={setSource} /></Row>
      <Permissions key={`${module}:${connector}`} module={module} connector={connector} before={before} available={data.available[connector]!} />
    </>
  )
}

function Permissions({ module, connector, before, available }: { module: string; connector: string; before: string[]; available: string[] }) {
  const cache = useQueryClient()
  return (
    <>
      {available.map((action) => {
        const on = before.includes(action)
        const label = action.replaceAll('_', ' ')
        return (
          <Row key={action} label={label}>
            <Checkbox label={label} checked={on} onCheckedChange={() => confirm({
              title: `${on ? 'Stop allowing' : 'Allow'} ${module} to ${label}?`, body: `This changes access to ${connector} for the whole organization.`,
              action: on ? 'Remove access' : 'Allow',
              run: async () => {
                const actions = on ? before.filter((one) => one !== action) : [...before, action]
                try { await call('integrations.change', { module, connector, before, actions }) }
                finally { await cache.invalidateQueries({ queryKey }) }
              },
            })} />
          </Row>
        )
      })}
    </>
  )
}
