import { useQuery, useQueryClient } from '@tanstack/react-query'
import { SquarePen } from 'lucide-react'
import { useId, useState } from 'react'
import { DangerRow, Loaded, Note, One, Row, SaveButton, Section, Status, useSave, useWeb } from '@/features/settings'
import { dollarsOf, exactTime } from '@/lib/format'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { call } from '@/services/platform'
import { Button, Input } from '@/ui'
import type { HostedApp } from '@shared/rest/apps'
import { askToDeploy } from './deploy'
import { capOf, deploying, statusOf } from './status'

const spent = (usd?: number) => (usd === undefined ? 'None yet' : dollarsOf(usd))

export function AppPage({ id, back }: { id: string; back(): void }) {
  const app = useQuery({ queryKey: ['apps', id], queryFn: () => call('apps.get', { id }), refetchInterval: ({ state: { data } }) => (data && deploying(data) ? 5_000 : 30_000) })
  return (
    <One from="Apps" back={back} title={app.data?.name}>
      <Loaded query={app} what="this app">
        {(data) => (data ? <Detail app={data} back={back} /> : <Section><Row label="This app was deleted, or it is somebody else's" /></Section>)}
      </Loaded>
    </One>
  )
}

function Detail({ app, back }: { app: HostedApp; back(): void }) {
  const web = useWeb()
  const client = useQueryClient()
  const { tone, word } = statusOf(app)
  return (
    <>
      <Stops app={app} />
      <Section>
        <Row label="Status" hint={app.deployedAt && `Deployed ${exactTime(app.deployedAt)}`}>
          <Status tone={tone}>{word}</Status>
          <Button size="sm" icon={SquarePen} onClick={() => askToDeploy(app.name)}>
            {app.state ? 'Deploy a new version with an agent' : 'Deploy with an agent'}
          </Button>
        </Row>
        {app.url && (
          <Row label="Address" hint={<span className="selectable break-all">{app.url}</span>}>
            <Button size="sm" onClick={() => void navigator.clipboard.writeText(app.url).then(() => notify('Copied'), failed("Couldn't copy the address"))}>
              Copy
            </Button>
            <Button size="sm" onClick={() => web.openUrl(app.url)}>
              Open
            </Button>
          </Row>
        )}
      </Section>
      <Costs app={app} />
      <Section title={app.state ? 'Move or delete' : 'Delete'}>
        {app.state && (
          <Row label="Move to your Vercel account" hint="Vercel then bills you, and the app leaves Nexus.">
            <Button size="sm" onClick={() => openOverlay('claim-app', { id: app.id, name: app.name })}>
              Move
            </Button>
          </Row>
        )}
        <DangerRow
          label="Delete app"
          action="Delete"
          confirm={{
            title: `Delete “${app.name}”?`,
            body: 'Its address stops working, and its Vercel project is deleted. This cannot be undone.',
            run: async () => {
              await call('apps.delete', { id: app.id })
              back()
              client.removeQueries({ queryKey: ['apps', app.id] })
              notify(`Deleted ${app.name}`, { tone: 'success' })
            },
          }}
        />
      </Section>
    </>
  )
}

/** Why hosting stopped or will, and what starts it again. */
function Stops({ app }: { app: HostedApp }) {
  const pays = useAccess().can('org.billing')
  if (!app.paused && !app.pauseAt && !app.creditPending) return null
  const toBilling = (
    <Button size="sm" className="mt-2" onClick={() => navigate('settings', { section: 'billing' })}>
      Open billing
    </Button>
  )
  return (
    <>
      {app.paused ? (
        <Note tone="danger">
          Hosting is paused. {app.paused === 'cap' ? 'Raise the monthly cap to start it again.' : pays ? 'Pay what is due in Billing to start it again.' : 'An owner has to pay what is due to start it again.'}
          {app.paused !== 'cap' && pays && <div>{toBilling}</div>}
        </Note>
      ) : (
        app.pauseAt && (
          <Note tone="warning">
            Hosting pauses on {exactTime(app.pauseAt)}. {app.spent >= app.cap ? 'Raise the monthly cap to keep it on.' : pays ? 'Pay what is due in Billing to keep it on.' : 'An owner has to pay what is due to keep it on.'}
            {app.spent < app.cap && pays && <div>{toBilling}</div>}
          </Note>
        )
      )}
      {app.creditPending && <Note>Vercel corrected this app&apos;s costs. Contact Nexus for the credit.</Note>}
    </>
  )
}

function Costs({ app }: { app: HostedApp }) {
  const { save, status, busy, error } = useSave(['apps'])
  const hint = useId()
  const [attempted, setAttempted] = useState<string>()
  const [typed, setTyped] = useState<string>()
  const cap = typed === undefined ? undefined : capOf(typed)
  const changed = typed !== undefined && Number(cap) !== app.cap
  const rejected = error && attempted === cap
  const store = async () => {
    if (!cap || !changed || busy) return
    setAttempted(cap)
    if (await save(() => call('apps.setCap', { id: app.id, usd: cap }))) setTyped(undefined)
  }
  return (
    <Section title="Costs" action={!error && status} foot="Vercel's list price plus Nexus's fee, from paid credits or the saved card. Granted credits do not pay for hosting. A signed contract keeps its rate.">
      <Row label="This month" hint={`Costs arrive about a day late${app.costsAt ? `. Updated ${exactTime(app.costsAt)}` : ''}`}>
        <span className="text-sm tabular-nums">
          {dollarsOf(app.spent)} of {dollarsOf(app.cap)}
        </span>
      </Row>
      <Row label="Last 30 days">
        <span className="text-sm tabular-nums">{spent(app.cost30d)}</span>
      </Row>
      <Row label="Since the first deployment">
        <span className="text-sm tabular-nums">{spent(app.costToDate)}</span>
      </Row>
      <Row label="Monthly cap" hint={
        <span id={hint}>
          {rejected ? <span role="alert" className="text-destructive">Not saved. {error}</span> : typed !== undefined && !cap ? 'An amount from $0.01 to $1,000,000' : 'Hosting pauses a day after the app reaches it'}
        </span>
      }>
        <SaveButton changed={changed} disabled={!cap || busy} onClick={() => void store()} />
        <Input unit="$" aria-label="Monthly cap in dollars" aria-describedby={hint} aria-invalid={!!rejected || (typed !== undefined && !cap)} inputMode="decimal" className="w-24!" disabled={busy} value={typed ?? app.cap.toFixed(2)} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && void store()} />
      </Row>
    </Section>
  )
}
