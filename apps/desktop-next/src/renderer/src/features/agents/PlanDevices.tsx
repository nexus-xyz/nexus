import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import type { PlanDevice, PlanSession } from '@shared/rest/planDevices'
import { CONFIRM_DEVICE, keepsLogins } from '@shared/planLogins'
import { type Refusal, refusalIn, sessionsCount, StopRefused, StopSessions } from '@/features/plans'
import { Row, Section, Status } from '@/features/settings'
import { dayOf } from '@/lib/format'
import { lookAtPlans, useKept } from '@/models/cloudPlans'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { knownSession, markStopped } from '@/models/sessions'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { Button, Dialog } from '@/ui'

const KEY = ['plan-devices']
const nameOf = ({ name, app }: PlanDevice) => name || app || 'Unnamed device'

/** The devices that the person allowed to use their plans in the cloud, and the way to take that back. */
export function PlanDevices() {
  const kept = useKept(({ view }) => !!view && Object.values(view.offers).some(keepsLogins))
  // The person came back from allowing this one: it is in the list now.
  const confirm = useKept(({ view }) => view?.confirm)
  // A server from before them has none to show.
  const read = useQuery({ queryKey: [...KEY, !confirm], queryFn: () => call('planDevices.list'), enabled: kept, retry: false }).data
  const [asked, setAsked] = useState<PlanDevice>()
  if (!kept || !read?.devices.length) return null
  return (
    <Section title="Devices" anchor="plan-devices" foot="These devices can use your plans in the cloud. Each needed your approval once.">
      {read.devices.map((one) => (
        <Row key={one.id} label={nameOf(one)} hint={[one.name && one.app, one.allowedAt && `Allowed ${dayOf(one.allowedAt)}`, one.sessions.length > 0 && `Started ${sessionsCount(one.sessions.length)}`].filter(Boolean).join(' · ')}>
          {one.here && <Status tone="good">This device</Status>}
          <Button size="sm" aria-label={`Remove ${nameOf(one)}`} onClick={() => setAsked(one)}>
            Remove
          </Button>
        </Row>
      ))}
      {asked && <Remove key={asked.id} device={asked} all={read.sessions} close={() => setAsked(undefined)} />}
    </Section>
  )
}

function Remove({ device, all, close }: { device: PlanDevice; all: readonly PlanSession[]; close(): void }) {
  const [stops, setStops] = useState(false)
  const [busy, setBusy] = useState(false)
  const [why, setWhy] = useState<Refusal>()
  const run = async () => {
    setBusy(true)
    setWhy(undefined)
    try {
      const { stopped, failed } = await call('planDevices.remove', { id: device.id, stopSessions: stops })
      markStopped(stopped)
      close()
      if (failed.length) {
        const names = failed.map((id) => all.find((one) => one.id === id)?.title || knownSession(id)?.row.title || 'Untitled session')
        const one = failed.length === 1 ? failed[0] : undefined
        notify(`Couldn't stop ${sessionsCount(failed.length)}`, {
          tone: 'error',
          stays: true,
          description: one ? `The device is removed. Check “${names[0]}”.` : `The device is removed. Check these sessions: ${names.join(', ')}.`,
          action: one ? { label: 'Open session', run: () => navigate('session', { session: one }) } : undefined,
        })
      }
      // It can be this one.
      lookAtPlans(true)
    } catch (error) {
      const refusal = refusalIn(error)
      if (refusal.code === CONFIRM_DEVICE) lookAtPlans(true)
      setWhy(refusal)
      setBusy(false)
    } finally {
      await queryClient.invalidateQueries({ queryKey: KEY })
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title={`Remove ${nameOf(device)}?`}
      description={`It can't use your Claude and ChatGPT plans in the cloud until you allow it again.${all.length ? ` Your cloud ${all.length === 1 ? 'session' : 'sessions'} on these plans can keep running, whichever device started ${all.length === 1 ? 'it' : 'them'}.` : ''}`}
      footer={
        <>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="danger" loading={busy} onClick={() => void run()}>
            Remove
          </Button>
        </>
      }
    >
      {all.length > 0 && <StopSessions sessions={all} stops={stops} onChange={setStops} />}
      <StopRefused why={why} />
    </Dialog>
  )
}
