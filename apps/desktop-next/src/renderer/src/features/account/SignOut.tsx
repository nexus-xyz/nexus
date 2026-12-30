import { useState } from 'react'
import { CONFIRM_DEVICE } from '@shared/planLogins'
import { type Refusal, refusalIn, sessionsCount, StopRefused, StopSessions } from '@/features/plans'
import { signOut } from '@/models/account'
import { lookAtPlans } from '@/models/cloudPlans'
import { markStopped } from '@/models/sessions'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { site } from '@/services/site'
import { Button, Dialog } from '@/ui'

/** Asks before a sign-out, and offers to stop the cloud sessions on a plan: once signed out the app cannot. */
export function SignOut({ sessions: open, works, close }: OverlayProps<'sign-out'>) {
  const [sessions, setSessions] = useState(open)
  const [stops, setStops] = useState(false)
  const [busy, setBusy] = useState(false)
  const [why, setWhy] = useState<Refusal>()
  const run = async () => {
    setBusy(true)
    setWhy(undefined)
    try {
      if (stops) {
        const { stopped, failed } = await call('planDevices.stopSessions')
        markStopped(stopped)
        if (failed.length) {
          setSessions(failed.map((id) => sessions.find((one) => one.id === id) ?? { id }))
          setStops(false)
          const one = failed.length === 1
          setWhy({ words: `Couldn't stop ${sessionsCount(failed.length)}. To try again, select “${one ? 'Stop this session too' : 'Stop these sessions too'}”. Otherwise, ${one ? 'it keeps' : 'they keep'} running after you sign out.` })
          return
        }
      }
      await signOut()
      close()
    } catch (error) {
      const refusal = refusalIn(error)
      if (refusal.code === CONFIRM_DEVICE) lookAtPlans(true)
      setWhy(refusal)
    } finally {
      setBusy(false)
    }
  }
  const one = sessions.length === 1
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title="Sign out?"
      description={[
        !site && 'Any other Nexus app on this computer signs out too.',
        works && 'Agents that work on this computer for this account stop.',
        sessions.length > 0 && `Your cloud ${one ? 'session' : 'sessions'} on your Claude or ChatGPT plan can keep running after you sign out.`,
      ].filter(Boolean).join(' ') || undefined}
      footer={
        <>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="danger" loading={busy} onClick={() => void run()}>
            Sign out
          </Button>
        </>
      }
    >
      {sessions.length > 0 && <StopSessions sessions={sessions} stops={stops} onChange={setStops} />}
      <StopRefused why={why} />
    </Dialog>
  )
}
