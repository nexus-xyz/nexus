import { useEffect, useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import { finishSlack, useSlack } from '../slack'

const WORDS = {
  unlinking: ['Slack disconnection pending', 'Nexus no longer uses Slack. Retry to also remove its access in Slack.', 'Retry disconnect'],
  linked: ['Slack connected', 'If you disconnect, Nexus stops posting as you and the Channels agent loses access.', 'Disconnect Slack'],
  off: ['Connect Slack', 'Post as yourself. Slack can grant access to send messages, open and read DMs, search messages, and update your status and Do Not Disturb settings.', 'Allow and connect Slack'],
  unknown: ['Slack settings', 'Check your connection to this workspace.', 'Retry'],
} as const

/** Connect or disconnect the person's Slack. Only their own press starts an authorization. */
export function Slack({ close }: OverlayProps<'slack'>) {
  const link = useSlack()
  const client = useQueryClient()
  const [busy, setBusy] = useState<'start' | 'browser' | 'stop'>()
  const [problem, setProblem] = useState<string>()
  const gone = useRef(false)
  useEffect(() => {
    gone.current = false
    return () => void (gone.current = true)
  }, [])

  const state = !link.data ? 'unknown' : link.data.unlinking ? 'unlinking' : link.data.linked ? 'linked' : 'off'
  const [title, copy, action] = WORDS[state]

  async function press() {
    setProblem(undefined)
    if (state === 'unknown') return void link.refetch()
    try {
      if (state === 'off') {
        setBusy('start')
        const { url, attempt } = await call('board.slackStart')
        await call('app.openExternal', { url })
        setBusy('browser')
        if (!(await finishSlack(attempt, () => gone.current))) throw new Error('expired')
      } else {
        setBusy('stop')
        await call('board.slackDisconnect')
      }
    } catch {
      setProblem(state === 'off' ? "Slack authorization didn't finish. Use your Nexus email and try again." : "Couldn't finish disconnecting. Try again.")
    }
    // A lost answer may still have changed it: the channels and the messages are read again.
    await client.invalidateQueries({ queryKey: ['board'] })
    if (!gone.current) setBusy(undefined)
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={title}
      mark={<ServiceGlyph id="slack" name="Slack" />}
      description={copy}
      footer={
        <>
          <Button onClick={close}>{busy === 'browser' ? 'Cancel connection' : state === 'off' ? 'Skip for now' : 'Back to Channels'}</Button>
          <Button variant={state === 'linked' || state === 'unlinking' ? 'danger' : 'primary'} loading={busy === 'start' || busy === 'stop'} disabled={!!busy || link.isPending} onClick={() => void press()}>
            {action}
          </Button>
        </>
      }
    >
      {state === 'off' && <p className="text-sm text-secondary">By connecting, you also allow Nexus Channels to start, read and control cloud sessions as you. Use the same email address for Slack and Nexus.</p>}
      {link.data?.user && <p className="text-sm text-faint">Slack member ID: {link.data.user}</p>}
      {busy === 'browser' && (
        <p role="status" className="text-sm text-secondary">
          Finish connecting in your browser.
        </p>
      )}
      {(problem || link.isError) && (
        <p role="alert" className="text-sm text-destructive">
          {problem ?? "Couldn't check Slack. Retry when your connection returns."}
        </p>
      )}
    </Dialog>
  )
}
