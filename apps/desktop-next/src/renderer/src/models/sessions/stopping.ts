import { notify } from '@/models/notices'
import { scopedStore } from '../scope'
import { liveNow } from './live'

// A Stop that is on its way: a cloud machine may have to wake for it, so it can take minutes.

/** How long the turn may go on after a Stop before the person hears that it may still run. */
export const CONFIRM = 120_000

/** The turn, by its start, that each session was told to stop. */
export const useStopping = scopedStore<Record<string, string | undefined>>(() => ({}))
const timers = new Map<string, ReturnType<typeof setTimeout>>()

const turnOf = (session: string) => liveNow(session)?.turn?.startedAt

/** Whether the turn that runs now was already told to stop. */
export const isStopping = (session: string) => {
  const told = useStopping.getState()[session]
  return told !== undefined && told === turnOf(session)
}

export function setStopping(session: string) {
  const turn = turnOf(session)
  if (!turn) return
  endStopping(session)
  useStopping.setState({ [session]: turn })
  timers.set(
    session,
    setTimeout(() => {
      if (isStopping(session)) notify("The agent didn't confirm the stop", { tone: 'error', stays: true, description: 'It may still be running. Press Stop to try again.' })
      endStopping(session)
    }, CONFIRM),
  )
}

/** The stop was refused, or is over. */
export function endStopping(session: string) {
  clearTimeout(timers.get(session))
  timers.delete(session)
  if (useStopping.getState()[session]) useStopping.setState({ [session]: undefined })
}
