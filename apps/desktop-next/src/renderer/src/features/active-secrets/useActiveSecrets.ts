import { useCallback, useEffect, useState } from 'react'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { heldFrom, type Held } from './active'

/** How long until an engine that could not be asked is asked again. */
const LATER_MS = 30_000
const NONE: Held[] = []

/**
 * What the agents of a session hold now. One question waits at the host until the list changes, so nothing is polled
 * while the engine is there. Not `up`: its cloud machine is asleep or gone, holds nothing, and is not asked. `gone` takes
 * out what was just revoked.
 */
export function useActiveSecrets(session: string, cloud: boolean, up: boolean) {
  const [held, setHeld] = useState<Held[]>([])
  useEffect(() => {
    if (!up) return
    let over = false
    let timer: ReturnType<typeof setTimeout>
    const ask = async (seen?: string) => {
      // Nobody looks, so nothing is asked.
      if (document.hidden) return void (timer = setTimeout(ask, LATER_MS, seen))
      const answer = await call('secrets.active', { session, cloud, seen }).catch(() => undefined)
      if (over) return
      // No answer says nothing about the files: what was there stays on screen, and its time still runs.
      if (answer) setHeld(heldFrom(answer.secrets, now()))
      if (answer?.seen === undefined) timer = setTimeout(ask, LATER_MS)
      else void ask(answer.seen)
    }
    void ask()
    return () => {
      over = true
      clearTimeout(timer)
    }
  }, [session, cloud, up])
  const gone = useCallback((ids: string[]) => setHeld((all) => all.filter((one) => !ids.includes(one.id))), [])
  return { held: up ? held : NONE, gone }
}
