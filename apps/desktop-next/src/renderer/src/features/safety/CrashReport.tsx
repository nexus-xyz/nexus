import { useState } from 'react'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input } from '@/ui'
import type { CrashSeen } from '@shared/contract'

/** What a crash report says, and the choice to send it. */
export function CrashReport({ crash, onClose }: { crash: CrashSeen; onClose(): void }) {
  const [note, setNote] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string>()
  const send = async () => {
    setSending(true)
    try {
      const { version, system } = await call('app.info')
      await call('notices.crash', { name: crash.name, message: crash.message, occurredAt: crash.occurredAt, version, system, note })
      onClose()
    } catch (failure) {
      setError(`Couldn't send it. ${(failure as Error).message}`)
      setSending(false)
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(still) => !still && onClose()}
      title="Nexus quit unexpectedly"
      description="Send a crash report so the Nexus team can fix it. It contains no prompts, code or files."
      footer={
        <>
          <Button onClick={() => onClose()}>Don&apos;t send</Button>
          <Button variant="primary" disabled={sending} onClick={() => void send()}>{sending ? 'Sending…' : 'Send report'}</Button>
        </>
      }
    >
      <FieldLabel label="What were you doing? (optional)">
        <Input placeholder="I had just opened a session and…" value={note} onChange={(e) => setNote(e.target.value)} />
      </FieldLabel>
      <details className="mt-3 text-sm text-muted-foreground">
        <summary>What&apos;s in the report</summary>
        <p className="selectable mt-1">{crash.name}: {crash.message}. Nexus {crash.appVersion}, your system and its version. Your note, and your name, email and organization, so that the team can answer.</p>
      </details>
      {error && <p role="alert" className="mt-2 text-sm text-destructive">{error}</p>}
    </Dialog>
  )
}
