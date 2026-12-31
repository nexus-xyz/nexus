import { useContext } from 'react'
import { useStartSignIn, waitsForOwner } from '@/features/plans'
import { cn } from '@/lib/cn'
import { useSignsIn } from '../login'
import { Card, type CardProps, OnPage } from './Card'

/** A start that waits for its person's own plan. The sign-in is the only answer, and only that person can give it. */
export function SignIn(props: CardProps) {
  const signsIn = useSignsIn(props.session)
  // Only the engine's newer protocol names it on the prompt. Before that it is the session's own.
  const of = (props.prompt as typeof props.prompt & { agent?: string | null }).agent ?? props.agent
  if (signsIn === undefined) return null
  if (!signsIn) return <Card title={waitsForOwner(of ?? undefined)} fullTitle agent={of} more={props.more} footer={null} beside>{null}</Card>
  return <Own {...props} of={of} />
}

function Own({ session, prompt, more, of }: CardProps & { of?: string | null }) {
  const { title, body, button } = useStartSignIn(session, of ?? undefined, prompt.summary)
  // A page keeps its own button in the corner of each card (Later).
  const page = useContext(OnPage)
  return (
    <Card title={title} fullTitle agent={of} more={more} footer={button} beside>
      {body && <div className={cn('[&>div:last-child]:pb-0', page && 'pb-5')}>{body}</div>}
    </Card>
  )
}
