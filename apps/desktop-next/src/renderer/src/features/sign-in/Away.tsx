import { useEffect, useState } from 'react'
import { Frame, useJoined } from '@/features/stage'
import { useAccount } from '@/models/account'
import { call } from '@/services/platform'

/** The page is open and nobody can say yet who it is for. It goes on by itself when Nexus answers. */
export function Away() {
  const auth = useAccount((s) => s.auth)
  const { away, until } = auth.status === 'checking' ? auth : {}
  const [now, setNow] = useState(Date.now)
  const left = until ? Math.ceil((until - now) / 1000) : 0
  useEffect(() => {
    if (left <= 0) return
    const timer = setTimeout(() => setNow(Date.now()), 1_000)
    return () => clearTimeout(timer)
  }, [now, left])
  useJoined([])
  return (
    <Frame waits title={away === 'busy' ? 'Nexus is busy' : "Can't reach Nexus"} next={{ label: 'Try again', disabled: left > 0, run: () => void call('auth.retry') }}>
      {away === 'busy' ? `Too many requests just now. It tries again by itself${left > 0 ? ` in ${left} ${left === 1 ? 'second' : 'seconds'}` : ''}.` : 'It tries again by itself. Nothing you have written is lost.'}
    </Frame>
  )
}
