import { useQueryClient } from '@tanstack/react-query'
import { type ReactNode, useRef, useState } from 'react'
import { FormRow, Loaded, Note, Row, Section, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useOffered } from '@/models/engineSettings'
import { changeMcpServer, type Offered, offersOf, runsOf, useMcpServers } from '@/models/mcpServers'
import { navigate } from '@/models/navigation'
import { closeOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Button, Input } from '@/ui'
import { useAim } from '@/ui/aim'
import type { McpServerInput } from '@shared/nexus-kit/protocol/types'
import type { Install } from '@shared/rest/catalog'

// MCP servers that others wrote. Each is a program that would run here as the person, or an address that agents would
// talk to, so what it is stands in full before the button that adds it.

/** What was typed for each server. A value lives in its field alone, not in state or a cache, and is gone with it. */
export function useValues() {
  const fields = useRef(new Map<string, HTMLInputElement>())
  return {
    field: (server: string, secret: string) => (one: HTMLInputElement | null) => void (one ? fields.current.set(`${server}/${secret}`, one) : fields.current.delete(`${server}/${secret}`)),
    withValues: (server: McpServerInput): McpServerInput => ({
      ...server,
      secrets: server.secrets?.map(({ name }) => {
        const value = fields.current.get(`${server.name}/${name}`)?.value
        return { name, ...(value && { value }) }
      }),
    }),
  }
}
export type Values = ReturnType<typeof useValues>

/** One server: what it runs, and a field for each value it needs. */
export function ServerOffer({ offer: { server, was, same }, values, lead, out }: { offer: Offered; values: Values; lead?: ReactNode; /** It is left out. */ out?: boolean }) {
  const remote = server.runs.kind === 'url'
  return (
    <div>
      <Row
        lead={lead}
        label={server.name}
        hint={
          <>
            <span className="block">{remote ? 'MCP server. Agents connect to:' : 'MCP server. Agents run this on your computer, with your permissions:'}</span>
            <code className="selectable my-1 block font-hint break-all whitespace-pre-wrap text-foreground">{runsOf(server.runs)}</code>
            {same ? <span className="block">Already in your MCP servers{same === server.name ? '' : ` as ${same}`}.</span> : was && <span className="block">You already have a server named {was}, so this one is added as {server.name}.</span>}
          </>
        }
      />
      {!same && !out && !!server.secrets?.length && (
        <div className={lead ? 'pl-8' : undefined}>
          {server.secrets.map(({ name }) => (
            <FormRow key={name} label={`${remote ? 'Header' : 'Environment variable'} ${name}`}>
              {(id) => <Input id={id} ref={values.field(server.name, name)} type="password" autoComplete="off" spellCheck={false} placeholder="Paste the value" />}
            </FormRow>
          ))}
        </div>
      )}
    </div>
  )
}
export const VALUES = "Values are saved in this computer's credential store. They never go to Nexus or the publisher. You can leave one empty and add it later in MCP servers."

export const Unverified = ({ trust }: { trust: string }) => trust !== 'nexus' && trust !== 'verified' && <Note tone="warning">Nexus hasn&apos;t verified this publisher. Add it only if you trust them.</Note>

export const OpenServers = () => (
  <Button
    size="sm"
    onClick={() => {
      closeOverlay()
      navigate('settings', { section: 'mcp' })
    }}
  >
    Open MCP servers
  </Button>
)

/** An MCP server of the catalog. */
export function AddServer({ item, referrer, renew }: { item: Install; referrer?: string; renew(): void }) {
  const servers = useMcpServers()
  if (!useOffered('mcpServers')) return <Note>MCP servers are added from their page on the web.</Note>
  return (
    <Loaded query={servers} what="your MCP servers">
      {(have) => <Adding item={item} offer={offersOf(item.servers, have.servers)[0]!} referrer={referrer} renew={renew} />}
    </Loaded>
  )
}

function Adding({ item, offer: now, referrer, renew }: { item: Install; offer: Offered; referrer?: string; renew(): void }) {
  const web = useWeb()
  const client = useQueryClient()
  const { signedIn } = useAccess()
  const values = useValues()
  const [added, setAdded] = useState<Offered>()
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const offer = added ?? now
  const aim = useAim(`${item.revision} ${offer.server.name}`)
  const add = async () => {
    setBusy(true)
    setProblem('')
    try {
      // Consent first, for exactly the revision that was shown.
      if ((await call('catalog.install', { item, referrer })).renew) return renew()
      await changeMcpServer({ kind: 'add', server: values.withValues(offer.server) })
      setAdded(offer)
      void client.invalidateQueries({ queryKey: ['catalog', 'installs'] })
    } catch (error) {
      setProblem((error as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return (
    <>
      <Section title="What will be added" foot={!added && !offer.same && !!offer.server.secrets?.length && VALUES}>
        <ServerOffer offer={offer} values={values} out={!!added} />
        {item.source && <Row label="Source" hint={<span className="break-all">{item.source}</span>} open={() => web.openUrl(item.source)} away />}
      </Section>
      {!added && !offer.same && <Unverified trust={item.trust} />}
      {problem && (
        <p role="alert" className="mb-3 text-sm text-destructive">
          Not added. {problem}
        </p>
      )}
      {added ? (
        <Note>
          <span className="block pb-2">Added as {added.server.name}. Agents that start from now on can use it.</span>
          <OpenServers />
        </Note>
      ) : (
        <Button variant="primary" loading={busy} disabled={!!offer.same || !signedIn} {...aim(() => void add())}>
          Add to Nexus
        </Button>
      )}
    </>
  )
}
