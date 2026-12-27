import { useRef, useState } from 'react'
import { showHidden } from '@shared/links'
import { provideSecret } from '@/models/sessions/answers'
import { agentName } from '@/lib/format'
import { Button, Input } from '@/ui'
import { Card, type CardProps, useAnswer, useArrive } from './Card'

const MOST = 64 * 1024

/**
 * The agent asks for a password or a key. What is typed lives in this field until it is sent: no draft, no message, no
 * log and no error holds it.
 */
export function Secret({ session, prompt, more, agent }: CardProps) {
  const { sent, error, answer, run } = useAnswer(session, prompt.requestId)
  const field = useRef<HTMLInputElement>(null)
  const [value, setValue] = useState('')
  const [problem, setProblem] = useState<string>()
  const { name, reason } = prompt.ask?.input ?? {}

  useArrive(field, () => field.current)

  const provide = () => {
    const secret = value.replace(/[\r\n]+$/, '')
    if (!secret) return setProblem('Enter the secret, or decline.')
    if (new TextEncoder().encode(secret).length > MOST) return setProblem('A secret can be 64 KB at most.')
    setProblem(undefined)
    setValue('')
    void run(() => provideSecret(session, prompt.requestId, secret))
  }
  return (
    <Card
      title={`${agentName(agent)} asks for a secret`}
      agent={agent}
      note="This agent is waiting for your answer."
      error={problem ?? error}
      more={more}
      footer={
        <>
          <Button disabled={sent} onClick={() => (setValue(''), void answer('deny'))}>
            Decline
          </Button>
          <Button variant="primary" disabled={sent} onClick={provide}>
            {sent ? 'Providing…' : 'Provide'}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-2">
        {typeof name === 'string' && <p className="selectable font-mono text-sm break-words text-foreground">{showHidden(name)}</p>}
        {typeof reason === 'string' && <p className="selectable text-sm break-words text-muted-foreground">{showHidden(reason)}</p>}
        <Input
          ref={field}
          type="password"
          autoComplete="off"
          spellCheck={false}
          aria-label="The secret"
          placeholder="Paste the secret…"
          value={value}
          disabled={sent}
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' || event.repeat || event.nativeEvent.isComposing) return
            event.preventDefault()
            provide()
          }}
        />
        <p className="text-xs text-muted-foreground">The secret isn&apos;t shown in the conversation. The agent uses it from a private file, which is deleted when the agent stops or after 15 minutes.</p>
      </div>
    </Card>
  )
}
