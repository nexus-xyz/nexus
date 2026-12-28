import { type CSSProperties, lazy, Suspense } from 'react'
import { FollowBar } from '@/features/side-pane'
import { sessionWidth, setIdeSizes, useIdeRoom, useIdeSizes } from '@/models/ide'
import { isProjectPlace } from '@/models/workbench/place'
import { pauseFollowing } from '@/models/workbench/follow'
import { Splitter, ViewBar } from '@/ui'
import { ProjectBar } from './ProjectBar'

// The parts of the IDE that the window lays out (app/Shell.tsx). What is in them loads with the first IDE.

const Workspace = lazy(() => import('@/features/files').then((m) => ({ default: m.Workspace })))
const SessionHeader = lazy(() => import('@/features/session').then((m) => ({ default: m.SessionHeader })))

/** The session's own bar, over the editor and the session. It has room for the window's buttons on both sides. */
export function IdeBar({ place, lead, trail }: { place: string; lead: string; trail: string }) {
  return (
    <div className="shrink-0" style={{ '--bar-lead': lead, '--bar-trail': trail } as CSSProperties}>
      {isProjectPlace(place) ? (
        <ProjectBar place={place} />
      ) : (
        <Suspense fallback={<ViewBar />}>
          <SessionHeader session={place} />
        </Suspense>
      )}
    </div>
  )
}

/** The files and the editor. What the person does there stops following the agent, as in the side pane. */
export function IdeFiles({ place }: { place: string }) {
  const stop = () => pauseFollowing(place)
  return (
    <div className="flex min-w-0 flex-1 flex-col" onPointerDownCapture={stop} onKeyDownCapture={stop}>
      {!isProjectPlace(place) && <FollowBar session={place} />}
      <Suspense>
        <Workspace place={place} />
      </Suspense>
    </div>
  )
}

/** Between the editor and the session. */
export function IdeEdge() {
  const { width, files } = useIdeSizes()
  const room = useIdeRoom()
  return (
    <Splitter
      side="right"
      value={sessionWidth(room, width, files)}
      min={sessionWidth(room, 0, files)}
      max={sessionWidth(room, room, files)}
      step={16}
      onChange={(width) => setIdeSizes({ width: Math.round(width) })}
      onReset={() => setIdeSizes({ width: undefined })}
      label="Resize the session"
      className="relative z-10 -mx-[3px]"
    />
  )
}
