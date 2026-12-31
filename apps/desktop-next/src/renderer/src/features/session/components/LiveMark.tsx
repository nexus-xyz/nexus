import { useLive } from '@/models/sessions'
import { BreathingMark, pickSolid, Solid } from '@/ui'

/** A little over the 14 px text beside it, so the 3D icon's depth and the breathing layers read (GPUI's `LIVE_MARK`). */
const LIVE = 18

/** The mark of an agent at work: a 3D icon, the same one for the whole turn, and another for the next. `starts`: the model has not begun, and the mark breathes. */
export function LiveMark({ session, starts }: { session: string; starts?: boolean }) {
  const turn = useLive(session, (s) => s.turn?.id)
  return <span className="flex shrink-0">{starts ? <BreathingMark size={LIVE} /> : <Solid solid={pickSolid(`${session} ${turn ?? ''}`)} size={LIVE} />}</span>
}
