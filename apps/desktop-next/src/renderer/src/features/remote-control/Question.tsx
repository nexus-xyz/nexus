import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { Button, Dialog } from '@/ui'
import { useAim } from '@/ui/aim'
import { answerDevice, notNow, turnOn } from './act'
import { CONSENT_BODY, CONTROL_BODY, keyOf, SIGN_IN_AGAIN, titleOf, TURN_ON_BODY } from './questions'
import { hold, useRemote } from './state'

/** What Remote control asks the person: whether to turn it on, and about a device that wants to control this computer. */
export function RemoteQuestion({ question, close }: OverlayProps<'remote-question'>) {
  const view = useRemote((s) => s.view)
  const [busy, setBusy] = useState<'yes' | 'no'>()
  const [refused, setRefused] = useState('')
  const key = keyOf(question)
  // A press that was on its way as the dialog came up allows nothing.
  const aim = useAim(key)
  /** Not now: it asks again at the next start of the app, or when the device asks again. */
  const later = () => {
    hold(key)
    close()
  }
  const run = (which: 'yes' | 'no', act: () => Promise<unknown>) => async () => {
    setBusy(which)
    setRefused('')
    try {
      await act()
      hold(key)
      close()
    } catch (error) {
      setRefused((error as Error).message)
      setBusy(undefined)
    }
  }
  // The first yes is to the question itself, and it needs a recent sign-in.
  const signsIn = question.kind !== 'control' && view?.control?.consent !== true && !view?.freshSignIn
  const yes =
    question.kind === 'control' ? { label: 'Allow', act: () => answerDevice(question.ask.deviceId, 'allow') }
    : question.kind === 'turn-on' ? { label: signsIn ? 'Sign in and turn on' : 'Turn on Remote control', act: () => turnOn(view) }
    : { label: signsIn ? 'Sign in again' : 'Enable', act: () => turnOn(view) }
  const body = question.kind === 'consent' ? CONSENT_BODY : question.kind === 'control' ? CONTROL_BODY : TURN_ON_BODY
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && later()}
      title={titleOf(question)}
      description={body}
      footer={
        <>
          <Button disabled={!!busy} onClick={question.kind === 'turn-on' ? run('no', () => notNow(question.ask.deviceId)) : later}>
            {question.kind === 'control' ? 'Later' : 'Not now'}
          </Button>
          {question.kind === 'control' && (
            <Button loading={busy === 'no'} disabled={!!busy} onClick={run('no', () => answerDevice(question.ask.deviceId, 'decline'))}>
              Don't allow
            </Button>
          )}
          <Button variant="primary" loading={busy === 'yes'} disabled={!!busy} {...aim(() => void run('yes', yes.act)())}>
            {yes.label}
          </Button>
        </>
      }
    >
      {signsIn && <p className="text-sm text-muted-foreground">{SIGN_IN_AGAIN}</p>}
      {refused && (
        <p role="alert" className="text-sm text-destructive">
          {refused}
        </p>
      )}
    </Dialog>
  )
}
