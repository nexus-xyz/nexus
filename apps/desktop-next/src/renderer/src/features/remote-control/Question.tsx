import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { Button, Dialog } from '@/ui'
import { useAim } from '@/ui/aim'
import { answerDevice, notNow, turnOn } from './act'
import { CONTROL_BODY, keyOf, STORED, titleOf, TURN_ON_BODY } from './questions'
import { hold, useRemote } from './state'

/** What a device of the person's asks for: to control this computer, or to turn Remote control on. */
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
  // The first time it is also the person's yes to what Nexus servers keep, and the engine takes it only after a recent sign-in.
  const first = question.kind === 'turn-on' && view?.control?.consent !== true
  const signsIn = first && !view?.freshSignIn
  const yes =
    question.kind === 'control' ? { label: 'Allow', act: () => answerDevice(question.ask.deviceId, 'allow') }
    : { label: signsIn ? 'Sign in and turn on' : 'Turn on Remote control', act: () => turnOn(view) }
  const body = question.kind === 'control' ? CONTROL_BODY : first && view?.control?.endToEnd !== true ? `${TURN_ON_BODY} ${STORED}` : TURN_ON_BODY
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
      {refused && (
        <p role="alert" className="text-sm text-destructive">
          {refused}
        </p>
      )}
    </Dialog>
  )
}
