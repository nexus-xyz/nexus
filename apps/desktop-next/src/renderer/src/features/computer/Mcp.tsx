import { Compass, PackageOpen, Plug, Plus, SquarePen, Trash2, Wrench } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { confirm, Loaded, Row, Section, Status, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useOffered } from '@/models/engineSettings'
import { askForFreshStore, isLost } from '@/models/freshStore'
import { changeMcpServer, missingOf, runsOf, useMcpServers } from '@/models/mcpServers'
import { navigate } from '@/models/navigation'
import { Button, EmptyState, IconButton, Switch } from '@/ui'
import { hasServiceMark, ServiceMark } from '@/ui/ServiceMark'
import type { McpServer } from '@shared/nexus-kit/protocol/types'
import { useDesktopData } from './data'
import { Kept } from './EngineSettings'
import { McpEdit } from './McpEdit'
import { SettingsFile } from './SettingsFile'

const TITLE = 'Your servers'
const FOOT = "A change applies the next time a session's agent starts."

export function McpServers() {
  const { signedIn } = useAccess()
  const servers = useMcpServers()
  const lost = !!useOffered('freshStore') && isLost(servers.error)
  return (
    <>
      <Section title="Included with Nexus">
        <Row icon={Wrench} label="Nexus tools">
          <Status tone="good">On</Status>
        </Row>
        <Row icon={Plug} label="Connectors" open={() => navigate('settings', { section: 'connections' })} />
      </Section>
      {lost ? (
        <EmptyState title="Couldn't load your servers" description={servers.error?.message} action={<Button size="sm" onClick={askForFreshStore}>Start fresh</Button>} />
      ) : (
        <Kept feature="mcpServers" query={servers} what="your servers" old={<ReadOnly />}>
          {(list) => <Mine servers={list.servers} />}
        </Kept>
      )}
      <Section title="More servers">
        <Row icon={PackageOpen} label="Import settings" hint="From Claude Code, Cursor or Codex on this computer." open={() => navigate('settings', { section: 'bring-setup' })} />
        {signedIn && <Row icon={Compass} label="Browse the catalog" hint="Servers that others published." open={() => navigate('settings', { section: 'catalog', row: 'mcp' })} />}
      </Section>
    </>
  )
}

const Runs = ({ children, names, remote }: { children: string; names: string[]; remote: boolean }) => (
  <>
    <span className="selectable font-hint break-all">{children}</span>
    {names.length > 0 && (
      <span className="block">
        {remote ? 'Headers' : 'Variables'}: {names.join(', ')}
      </span>
    )}
  </>
)

function Mine({ servers }: { servers: McpServer[] }) {
  /** The one that is open. `new`: one more. */
  const [open, setOpen] = useState<McpServer | 'new'>()
  return (
    <>
      <Section
        title={TITLE}
        foot={servers.length > 0 && FOOT}
        anchor="servers"
        action={
          <Button size="sm" icon={Plus} onClick={() => setOpen('new')}>
            Add server
          </Button>
        }
      >
        {servers.map((server) => (
          <Server key={server.name} server={server} edit={() => setOpen(server)} />
        ))}
        {servers.length === 0 && <Row label="No servers yet" />}
      </Section>
      {open && <McpEdit {...(open !== 'new' && { server: open })} close={() => setOpen(undefined)} />}
    </>
  )
}

/** Known by its name or by its address: `https://mcp.linear.app` is Linear. The logo is the app's own, and nothing is asked of the server. */
function Mark({ name, url }: { name: string; url: string | undefined }) {
  // Only the domain that somebody bought counts: `linear.example.com` is Example's.
  const site = url && URL.canParse(url) ? new URL(url).hostname.split('.').at(-2) : undefined
  return <ServiceMark id={site && hasServiceMark(site) ? site : name} name={name} />
}

function Server({ server, edit }: { server: McpServer; edit(): void }) {
  const { name, on, runs, problem } = server
  const { save, status, busy } = useSave()
  const missing = missingOf(server)
  const remove = () =>
    confirm({
      title: `Delete “${name}”?`,
      body: "Sessions that start after this can't use it. Its saved values are deleted too.",
      action: 'Delete',
      danger: true,
      run: () => changeMcpServer({ kind: 'remove', name }),
    })
  const wrong: ReactNode = problem === 'plugin' ? "It came from a plugin and can't be used here. Delete it." : problem ? "Agents can't use this name. Edit it to change the name." : undefined
  return (
    <Row
      lead={<Mark name={name} url={runs.kind === 'url' ? runs.url : undefined} />}
      label={name}
      hint={
        <>
          <Runs remote={runs.kind === 'url'} names={server.secrets.map((one) => one.name)}>
            {runsOf(runs)}
          </Runs>
          {wrong && <span className="block text-warning">{wrong}</span>}
        </>
      }
    >
      {status}
      {!wrong && on && missing.length > 0 && <Status tone="waiting">{missing.length === 1 ? 'Needs a value' : `Needs ${missing.length} values`}</Status>}
      {problem !== 'plugin' && <IconButton icon={SquarePen} label={`Edit ${name}`} onClick={edit} />}
      <IconButton icon={Trash2} label={`Delete ${name}`} onClick={remove} />
      {!wrong && <Switch label={name} checked={on} disabled={busy} onCheckedChange={(next) => void save(() => changeMcpServer({ kind: 'turn', name, on: next }))} />}
    </Row>
  )
}

/** With an engine that cannot change them: as the settings file has them. */
function ReadOnly() {
  const data = useDesktopData()
  return (
    <Loaded query={data} what="your servers">
      {({ mcpServers, settingsPath }) => (
        <>
          <Section
            title={TITLE}
            foot="To add or change a server here, update Nexus on this computer."
            anchor="servers"
            action={
              <Button size="sm" loading={data.isFetching} onClick={() => void data.refetch()}>
                Refresh
              </Button>
            }
          >
            {mcpServers.map(({ name, enabled, command, args, url, secretNames }) => (
              <Row key={name} lead={<Mark name={name} url={url ?? undefined} />} label={name} hint={<Runs remote={!!url} names={secretNames}>{runsOf(url ? { kind: 'url', url } : { kind: 'command', command, args })}</Runs>}>
                <Status tone={enabled ? 'good' : 'quiet'}>{enabled ? 'On' : 'Off'}</Status>
              </Row>
            ))}
            {mcpServers.length === 0 && <Row label="No servers yet" />}
          </Section>
          <SettingsFile path={settingsPath} />
        </>
      )}
    </Loaded>
  )
}
