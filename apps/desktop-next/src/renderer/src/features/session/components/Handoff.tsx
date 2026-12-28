import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { configureSession, useSessionRow } from '@/models/sessions'
import { agentName } from '@/lib/format'
import { Button, Checkbox, Dialog, Tabs, TabsList, TabsTrigger } from '@/ui'
import { keepHandoff, lastHandoff } from '../handoff'

/** Asks before another agent takes over: it gets the conversation, and someone else may pay. */
export function Handoff({ session, to, via, model, account, close }: OverlayProps<'handoff'>) {
  const row = useSessionRow(session)
  const [asked, setAsked] = useState(() => ({ ...lastHandoff(), ...(via && { via }) }))
  const [busy, setBusy] = useState(false)
  const name = agentName(to)
  async function go() {
    setBusy(true)
    keepHandoff(asked)
    if (await configureSession(session, { agent: to, expectedAgent: row?.agent, via: asked.via, model, account: asked.via === 'subscription' ? account : undefined })) close()
    else setBusy(false)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title={`Continue with ${name}?`}
      description={`${name} gets your original request, the recent messages, the commands and the list of changed files. ${agentName(row?.agent)} stops.`}
      footer={
        <>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" autoFocus loading={busy} onClick={() => void go()}>
            {busy ? 'Preparing…' : 'Switch'}
          </Button>
        </>
      }
    >
      <div className="flex items-center gap-3 text-sm">
        <span className="text-muted-foreground">Billed to</span>
        <Tabs value={asked.via} onValueChange={(via) => setAsked({ ...asked, via })}>
          <TabsList>
            <TabsTrigger value="subscription">My plan</TabsTrigger>
            <TabsTrigger value="nexus">Organization</TabsTrigger>
          </TabsList>
        </Tabs>
      </div>
      <label className="flex items-center gap-2 text-sm text-muted-foreground">
        <Checkbox checked={asked.skip} onCheckedChange={(skip) => setAsked({ ...asked, skip })} label="Don't ask again" />
        Don't ask again
      </label>
    </Dialog>
  )
}
