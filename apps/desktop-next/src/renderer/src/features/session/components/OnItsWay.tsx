import { useEffect, useState } from 'react'
import { useOnItsWay } from '@/models/sessions'
import { useSending } from '../sending'

/** Most messages arrive sooner than this, in ms: words for each would only flash. */
const QUICK = 1_200
/** What a sent message waits for, in the place of its buttons, so nothing moves when it arrives. */
export function OnItsWay({ id, session }: { id: string; session: string }) {
  // A cloud start tells of itself.
  const one = useOnItsWay(id)
  const words = useSending(session)
  const [slow, setSlow] = useState(false)
  const at = one?.at
  useEffect(() => {
    if (at === undefined) return
    const timer = setTimeout(() => setSlow(true), at + QUICK - Date.now())
    return () => clearTimeout(timer)
  }, [at])
  // The line of a start tells instead. The buttons of the message get their place all the same.
  if (!one) return <div className="-mb-0.5 h-[22px]" />
  return (
    <p role="status" className="-mb-0.5 h-[22px] text-xs leading-[22px] text-muted-foreground">
      {slow && (one.up ? words : one.server === 'local' ? 'Waiting for Nexus to start on this computer. Your message then goes by itself.' : 'Waiting for the connection. Your message then goes by itself.')}
    </p>
  )
}
