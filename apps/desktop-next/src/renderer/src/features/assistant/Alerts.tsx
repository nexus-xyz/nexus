import { useQuery } from '@tanstack/react-query'
import { DangerRow, Loaded, One, Row, Section, useSave, useWeb } from '@/features/settings'
import { useScopeEpoch } from '@/models/scope'
import { call } from '@/services/platform'
import { Select, Switch } from '@/ui'
import type { Cadence, Watch, WatchChange } from '@shared/nexus-agent/settings'
import { hourOf } from '@shared/nexus-agent/words'
import { useLook, useWatches } from './parts'
import { alertLine, CADENCE, firedText, targetName, whenText } from './words'

const at = (time: string) => new Date(time).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })
const nameOf = (watch: Watch) => [targetName(watch.target), watch.title].filter(Boolean).join(' · ')

/** What Nexus watches for this person (GPUI's Watches). A service that keeps none has no such section here. */
export function Alerts({ open }: { open(id: string): void }) {
  const query = useWatches()
  const { save, status, busy } = useSave(['nexus', 'watches'])
  if (query.isError && !query.data) return <Section title="Alerts"><Loaded query={query} what="the alerts">{() => null}</Loaded></Section>
  const view = query.data
  if (!view) return null
  return (
    <Section title="Alerts" hint="Nexus tells you when something happens. An alert never acts by itself." foot={`Ask Nexus to make one, such as “Tell me when PR #482 merges”. ${view.max} at most.`} anchor="alerts" action={status}>
      {view.watches.map((watch) => (
        <Row key={watch.id} label={nameOf(watch)} hint={[alertLine(watch), watch.lastFired && `Last: ${firedText(watch, watch.lastFired)}, ${at(watch.lastFired.at)}`].filter(Boolean).join(' · ')} open={() => open(watch.id)}>
          {!watch.ended && <Switch label={nameOf(watch)} disabled={busy} checked={!watch.paused} onCheckedChange={(on) => void save(() => call('nexus.changeWatch', { id: watch.id, change: { paused: !on } }))} />}
        </Row>
      ))}
      {view.watches.length === 0 && <Row label="No alerts" />}
    </Section>
  )
}

/** On since the person said yes in a session. There is nothing to show before that, and it is asked for there. */
export function MorningLook() {
  const on = useLook().data?.on
  const { save, status, busy } = useSave(['nexus', 'look'])
  if (!on) return null
  return (
    <Section title="Suggestions" action={status}>
      <Row label="Look for work every weekday morning" hint={`At ${hourOf(on.at)}. Nexus only suggests, and you decide what starts.`}>
        <Switch label="Look for work every weekday morning" disabled={busy} checked onCheckedChange={() => void save(() => call('nexus.stopLook', { id: on.id }))} />
      </Row>
    </Section>
  )
}

export function AlertPage({ id, back }: { id: string; back(): void }) {
  const epoch = useScopeEpoch()
  const query = useQuery({ queryKey: ['nexus', 'watches', 'one', id, epoch], queryFn: () => call('nexus.watch', { id }), retry: false })
  const watch = query.data?.watch
  return (
    <One from="Permissions" back={back} title={watch && nameOf(watch)} hint={watch?.said && `You asked: “${watch.said}”`}>
      <Loaded query={query} what="this alert">
        {(data) => (data ? <Detail watch={data.watch} history={data.history} back={back} /> : <Section><Row label="This alert no longer exists." /></Section>)}
      </Loaded>
    </One>
  )
}

function Detail({ watch, history, back }: { watch: Watch; history: Watch['lastFired'][]; back(): void }) {
  const web = useWeb()
  const { save, status, busy } = useSave(['nexus', 'watches'])
  const change = (next: WatchChange) => void save(() => call('nexus.changeWatch', { id: watch.id, change: next }))
  const lock = !!watch.ended
  return (
    <>
      <Section action={status}>
        <Row label="Alert on" hint={watch.ended && `Ended ${at(watch.ended)}`} lock={lock}>
          <Switch label="Alert on" disabled={busy} checked={!watch.paused && !lock} onCheckedChange={(on) => change({ paused: !on })} />
        </Row>
        <Row label="Condition" lock={lock}>
          <Select label="Condition" disabled={busy} className="max-w-72" value={watch.every ? 'every' : 'once'} onValueChange={(value: 'every' | 'once') => change({ every: value === 'every' })} options={[{ value: 'once', label: whenText(watch.target, false) }, { value: 'every', label: whenText(watch.target, true) }]} />
        </Row>
        <Row label="Frequency" lock={lock}>
          <Select label="Frequency" disabled={busy} value={watch.cadence} onValueChange={(cadence: Cadence) => change({ cadence })} options={Object.entries(CADENCE).map(([value, label]) => ({ value: value as Cadence, label }))} />
        </Row>
        <Row label="End date" hint={at(watch.until)} lock={lock}>
          <Select label="End date" placeholder="Change" disabled={busy} value={undefined} onValueChange={(days: string) => change({ days: Number(days) })} options={[1, 7, 14, 30].map((days) => ({ value: String(days), label: days === 1 ? '1 day from now' : `${days} days from now` }))} />
        </Row>
        <Row label="Also add to the session" hint="You always get a notification." lock={lock}>
          <Switch label="Also add to the session" disabled={busy} checked={watch.tells.includes('thread')} onCheckedChange={(on) => change({ tells: on ? ['push', 'thread'] : ['push'] })} />
        </Row>
        <Row label="Source" open={() => web.openUrl(watch.link)} away />
      </Section>
      <Section title="History">
        {history.flatMap((one) => (one ? [<Row key={one.at} label={firedText(watch, one)} hint={one.told.length ? at(one.at) : `${at(one.at)} · Paused, nothing was sent`} />] : []))}
        {history.length === 0 && <Row label="Nothing yet" />}
      </Section>
      <Section>
        <DangerRow label="Delete alert" action="Delete" confirm={{ title: `Delete the alert for ${targetName(watch.target)}?`, body: 'Nexus stops checking it.', run: () => call('nexus.deleteWatch', { id: watch.id }).then(back) }} />
      </Section>
    </>
  )
}
