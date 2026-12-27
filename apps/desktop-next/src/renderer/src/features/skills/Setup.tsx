import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { visible } from '@/lib/visible'
import { Loaded, Note, Row, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useOffered } from '@/models/engineSettings'
import { changeMcpServer, type Offered, offersOf, useMcpServers } from '@/models/mcpServers'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Checkbox } from '@/ui'
import { useAim } from '@/ui/aim'
import type { McpServer } from '@shared/nexus-kit/protocol/types'
import type { Install } from '@shared/rest/catalog'
import { MAX_INSTRUCTIONS, planSetup, type Plan } from './plan'
import { OpenServers, ServerOffer, Unverified, useValues, VALUES } from './Servers'

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
const and = (parts: string[]) => (parts.length > 1 ? `${parts.slice(0, -1).join(', ')} and ${parts.at(-1)!}` : parts.join(''))

interface Props {
  item: Install
  /** Who shared it, by handle. */
  referrer?: string
  renew(): void
}

/** What adding a setup changes, and the button that does it. */
export function AddSetup(props: Props) {
  const servers = useMcpServers()
  const offered = useOffered('mcpServers')
  if (!offered || props.item.servers.length === 0) return <Setup {...props} />
  return (
    <Loaded query={servers} what="your MCP servers">
      {(have) => <Setup {...props} have={have.servers} />}
    </Loaded>
  )
}

/** `have`: the MCP servers there are. None when they cannot be added from here. */
function Setup({ item, referrer, renew, have }: Props & { have?: McpServer[] }) {
  const client = useQueryClient()
  const { signedIn } = useAccess()
  const has = useQuery({
    queryKey: ['skills', 'has'],
    queryFn: async () => ({
      skills: (await call('catalog.mine')).map((s) => s.name),
      instructions: await call('instructions.get').then((i) => i.text, () => null),
    }),
    enabled: signedIn,
    gcTime: 0,
  })
  const values = useValues()
  /** The servers that the person left out, by their place in the setup. */
  const [out, setOut] = useState<Record<number, boolean>>({})
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<{ added: string; problem: string; plan?: Plan; offers?: Offered[] }>({ added: '', problem: '' })
  const offers = result.offers ?? (have ? offersOf(item.servers, have) : [])
  const servers = offers.filter((one, at) => !one.same && !out[at]).map((one) => one.server)
  const aim = useAim(`${item.revision} ${servers.map((one) => one.name).join(' ')}`)
  const add = async (plan: Plan) => {
    setBusy(true)
    setResult({ added: '', problem: '' })
    const failed: string[] = []
    let skills = 0
    let rules = false
    let tools = 0
    const attempt = (what: string, change: Promise<unknown>, done: () => void) => change.then(done, (e: Error) => failed.push(`${what}: ${e.message}`))
    try {
      // Consent first: Gateway records the reviewed revision, then this account saves what it saw.
      if ((await call('catalog.install', { item, referrer })).renew) return renew()
      for (const skill of plan.skills) await attempt(skill.name, call('catalog.save', { content: skill.content }), () => skills++)
      if (plan.instructions !== null) {
        const text = plan.instructions
        await attempt('Instructions', call('instructions.get').then((now) => call('instructions.set', { text, version: now.version })), () => (rules = true))
      }
      for (const server of servers) await attempt(server.name, changeMcpServer({ kind: 'add', server: values.withValues(server) }), () => tools++)
      const parts = [skills ? count(skills, 'skill') : '', rules ? 'your instructions' : '', tools ? count(tools, 'MCP server') : ''].filter(Boolean)
      if (!failed.length) {
        const added = parts.length ? `Added to Nexus: ${parts.join(', ')}.` : 'Added. Nothing new to save.'
        setResult({ added, problem: '', plan, offers })
        notify(added, { tone: 'success' })
      } else setResult({ added: '', problem: `${parts.length ? `Added part of ${item.title}. Some entries failed or were skipped.` : `Couldn't add ${item.title}. Check your setup before trying again.`} ${failed.join(' ')}` })
    } catch (e) {
      setResult({ added: '', problem: (e as Error).message })
    } finally {
      await client.invalidateQueries({ queryKey: ['skills'] })
      setBusy(false)
    }
  }
  return (
    <Loaded query={has} what="what you already have">
      {(existing) => {
        const plan = result.plan ?? planSetup(item, existing)
        const nothing = plan.skills.length === 0 && plan.instructions === null && servers.length === 0
        const adds = [plan.skills.length ? count(plan.skills.length, 'skill') : '', plan.instructions !== null ? 'your instructions' : '', servers.length ? count(servers.length, 'MCP server') : ''].filter(Boolean)
        const already = plan.steps.length + offers.length > 0 && plan.steps.every((s) => s.skip && !s.skip.includes(`${MAX_INSTRUCTIONS / 1024} KiB`)) && (offers.length ? offers.every((one) => one.same) : !item.servers.length)
        const asks = servers.some((one) => one.secrets?.length)
        return (
          <>
            <Section title="What will be added" foot={`${adds.length ? `Adds ${and(adds)}, as a copy` : 'A copy'} of version ${item.version}. You're asked before a later version is added.${asks && !result.added ? ` ${VALUES}` : ''}`}>
              {plan.steps.map((step) => (
                <Row key={`${step.kind}/${step.name}`} label={visible(step.name)} hint={step.skip || (step.kind === 'skill' ? 'Saved as your skill.' : 'Added to your instructions. New agent sessions read them.')} />
              ))}
              {offers.map((offer, at) => (
                <ServerOffer
                  key={at}
                  offer={offer}
                  values={values}
                  out={!!out[at] || !!result.added}
                  lead={<Checkbox label={`Add ${offer.server.name}`} checked={!offer.same && !out[at]} disabled={!!offer.same || busy || !!result.added} onCheckedChange={(next) => setOut((all) => ({ ...all, [at]: next !== true }))} />}
                />
              ))}
              {!have && item.servers.map((s, at) => <Row key={at} label={s.name} hint="Skipped. MCP servers can't be added from here." />)}
              {plan.steps.length + item.servers.length === 0 && <Row label="This setup has nothing to add." />}
            </Section>
            {servers.length > 0 && !result.added && <Unverified trust={item.trust} />}
            {result.problem && (
              <p role="alert" className="mb-3 text-sm text-destructive">
                {result.problem}
              </p>
            )}
            {(result.added || nothing) && !busy && (
              <Note>
                {result.added || (already ? 'Everything in it is already in Nexus.' : 'There is nothing to add.')}
                {result.added && servers.length > 0 && (
                  <span className="block pt-2">
                    <OpenServers />
                  </span>
                )}
              </Note>
            )}
            <Button variant="primary" loading={busy} disabled={nothing || !!result.added || !signedIn} {...aim(() => void add(plan))}>
              Add to Nexus
            </Button>
          </>
        )
      }}
    </Loaded>
  )
}
