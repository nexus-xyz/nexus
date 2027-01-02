import { type Row, useLive } from '@/models/sessions'
import { CallPicture } from './CallLogo'
import { LiveMark } from './LiveMark'
import { callNow, LiveCall, liveCall } from './LiveCall'
import { CardRow } from './StepRow'

const THINKS = liveCall('Thinking')
const callOf = (last: Row | undefined) => (last?.kind === 'tool' && last.state === 'running' ? callNow(last) : THINKS)

/** The row of a step that has not come yet. It looks as one, so the step takes its place and nothing moves. */
export function NowRow({ session }: { session: string }) {
  const call = useLive(session, ({ rows }) => callOf(rows.at(-1)))
  return (
    // The last line says it to a screen reader (NowLine).
    <div aria-hidden>
      <CardRow picture={call === THINKS ? <span className="-mx-px"><LiveMark session={session} /></span> : <CallPicture of="other" />} run="running">
        <LiveCall call={call} className="gap-1.5" />
      </CardRow>
    </div>
  )
}
