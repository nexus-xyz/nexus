import { tools } from '@/models/registry'
import { resumeFollowing, useFollow, useIsManual } from '@/models/workbench/follow'
import { Button } from '@/ui'

/** The person took over, and the agent went on: how to follow it again. */
export function FollowBar({ session }: { session: string }) {
  const manual = useIsManual(session)
  const target = useFollow((s) => s.target[session])
  const missed = useFollow((s) => s.missed[session]) ?? 0
  if (!manual || !target) return null
  const newest = `${tools.get(target.tool)?.label ?? target.tool}${target.path ? ` · ${target.path}` : ''}`
  return (
    <div className="flex shrink-0 justify-center border-b border-border py-1">
      <Button size="sm" className="rounded-full" title={`Paused: you clicked in the pane. Newest: ${newest}. Click to follow the agent again.`} onClick={() => resumeFollowing(session)}>
        Resume following{missed > 0 && ` · ${missed} new`}
      </Button>
    </div>
  )
}
