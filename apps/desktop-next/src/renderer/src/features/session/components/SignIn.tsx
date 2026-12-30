import { useStartSignIn } from '@/features/plans'
import { Card, type CardProps } from './Card'

/** A start that waits for its person's own plan. The sign-in is the only answer, from this device or another one. */
export function SignIn({ session, prompt, more, agent }: CardProps) {
  // Only the engine's newer protocol names it on the prompt. Before that it is the session's own.
  const of = (prompt as typeof prompt & { agent?: string | null }).agent ?? agent
  const { title, body, button } = useStartSignIn(session, of ?? undefined, prompt.summary)
  return (
    <Card title={title} fullTitle agent={of} more={more} footer={button}>
      {body && <div className="[&>div:last-child]:pb-0">{body}</div>}
    </Card>
  )
}
