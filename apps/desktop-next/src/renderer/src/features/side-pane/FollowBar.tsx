import { tools } from '@/models/registry'
import { resumeFollowing, resumeLabel, useFollow, useIsManual } from '@/models/workbench/follow'
import { LocateFixed } from 'lucide-react'
import { Button, IconButton } from '@/ui'

/** The person took over, and the agent went on: an icon in the pane's head to follow it again. A dot says there is news. */
export function ResumeButton({ session }: { session: string }) {
  const manual = useIsManual(session)
  const target = useFollow((s) => s.target[session])
  const missed = useFollow((s) => s.missed[session]) ?? 0
  if (!manual || !target) return null
  return (
    <span className="relative inline-flex shrink-0">
      <IconButton icon={LocateFixed} label={resumeLabel(missed)} onClick={() => resumeFollowing(session)} />
      {missed > 0 && <i aria-hidden className="pointer-events-none absolute top-1 right-1 size-[7px] rounded-full bg-foreground ring-2 ring-background" />}
    </span>
  )
}

/** The IDE's way back, a row over the editor: the IDE has no pane head to put the icon in. */
export function FollowBar({ session }: { session: string }) {
  const manual = useIsManual(session)
  const target = useFollow((s) => s.target[session])
  const missed = useFollow((s) => s.missed[session]) ?? 0
  if (!manual || !target) return null
  const newest = `${tools.get(target.tool)?.label ?? target.tool}${target.path ? ` · ${target.path}` : ''}`
  return (
    <div className="flex shrink-0 justify-center border-b border-border py-1">
      <Button size="sm" className="rounded-full" title={`Paused: you clicked in the pane. Newest: ${newest}. Click to follow the agent again.`} onClick={() => resumeFollowing(session)}>
        {resumeLabel(missed)}
      </Button>
    </div>
  )
}
