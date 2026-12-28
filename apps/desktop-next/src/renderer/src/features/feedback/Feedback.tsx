import { useState } from 'react'
import { MAX_FEEDBACK, type FeedbackKind } from '@shared/rest/feedback'
import { useSignedIn } from '@/models/account'
import { useNavigation } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog, Tabs, TabsList, TabsTrigger, Textarea } from '@/ui'

const KINDS: [FeedbackKind, string, string][] = [
  ['bug', 'Bug', 'What happened, and what did you expect?'],
  ['idea', 'Idea', 'What would make Nexus better for you?'],
  ['other', 'Other', "What's on your mind?"],
]
/** What the person wrote and did not send, until the app closes. */
let draft: { kind: FeedbackKind; message: string } = { kind: 'bug', message: '' }

export function Feedback({ close }: OverlayProps<'feedback'>) {
  const account = useSignedIn()
  const [{ kind, message }, setDraft] = useState(draft)
  const [state, setState] = useState<'idle' | 'busy' | 'sent'>('idle')
  const [problem, setProblem] = useState('')
  const change = (next: Partial<typeof draft>) => setDraft((now) => (draft = { ...now, ...next }))
  const length = [...message].length

  const send = async () => {
    if (state !== 'idle' || !message.trim()) return
    setState('busy')
    setProblem('')
    try {
      const { version, system } = await call('app.info')
      // The name of the view alone: which session it is stays here.
      await call('feedback.send', { kind, message, screen: `/${useNavigation.getState().route.name}`, version, system })
      draft = { kind: 'bug', message: '' }
      setState('sent')
    } catch (error) {
      setProblem(/not configured/i.test(String(error)) ? "This Nexus server can't receive feedback yet." : "Your feedback wasn't sent. Your text is still here, so try again.")
      setState('idle')
    }
  }

  if (state === 'sent') {
    return (
      <Dialog
        open
        onOpenChange={(open) => !open && close()}
        title="Thanks for your feedback"
        description={`The Nexus team reads every message.${account?.email ? ` If we need more, we will write to ${account.email}.` : ''}`}
        footer={
          <Button variant="primary" autoFocus onClick={close}>
            Done
          </Button>
        }
      />
    )
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Send feedback"
      description="Tell the Nexus team what broke, what you would like, or anything else."
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" loading={state === 'busy'} disabled={!message.trim()} onClick={() => void send()}>
            Send
          </Button>
        </>
      }
    >
      <Tabs value={kind} onValueChange={(next) => change({ kind: next as FeedbackKind })}>
        <TabsList>
          {KINDS.map(([id, label]) => (
            <TabsTrigger key={id} value={id}>
              {label}
            </TabsTrigger>
          ))}
        </TabsList>
      </Tabs>
      <Textarea
        autoFocus
        aria-label="Your message"
        rows={6}
        value={message}
        placeholder={KINDS.find(([id]) => id === kind)![2]}
        onChange={(event) => change({ message: [...event.target.value].slice(0, MAX_FEEDBACK).join('') })}
        onKeyDown={(event) => {
          if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey)) return
          event.preventDefault()
          void send()
        }}
      />
      <p className="-mt-2 text-xs text-muted-foreground">
        The team sees your name, email and organization, the app version and the type of page you&apos;re on.
        {length >= MAX_FEEDBACK - 500 && <span className="ml-2 font-hint text-foreground">{`${length.toLocaleString()} of ${MAX_FEEDBACK.toLocaleString()}`}</span>}
      </p>
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
    </Dialog>
  )
}
