import { keyCaps } from '@/models/keys'
import { type CSSProperties, Suspense, useEffect, useState } from 'react'
import { ExternalLink, Maximize2, Minimize2, X } from 'lucide-react'
import { useIsIde } from '@/models/ide'
import { closePane, setMaximized, setSessionPaneWidth, useMaximized, useSessionPaneWidth } from '@/models/pane'
import { part, tools } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { PANE, setPaneWidth, usePhone, useSettings } from '@/models/settings'
import { bringBack, detach, DETACHABLE, isElsewhere, showElsewhere, useElsewhere } from '@/models/workbench/detach'
import { pauseFollowing, seen } from '@/models/workbench/follow'
import { failed } from '@/models/notices'
import { platform } from '@/services/platform'
import { cn } from '@/lib/cn'
import { Button, EmptyState, IconButton, Splitter, ViewBar } from '@/ui'
import { ResumeButton } from './FollowBar'
import { TabStrip } from './TabStrip'
import { hideConnection, useDetails } from './details'

const ConnectionView = part<{ session: string }>(() => import('./Connection').then((m) => m.ConnectionView))

/** The pane beside a session, with the tools that features registered (`defineTool`). */
export function SidePane({ session, tool, drawer }: { session: string; tool: string; drawer?: boolean }) {
  const usual = useSettings((s) => s.paneWidth)
  const width = useSessionPaneWidth(session) ?? usual
  const max = useMaximized(session)
  const Tool = tools.get(tool)?.component
  const ide = useIsIde(session)
  const phone = usePhone()
  useEffect(() => {
    seen(session, tool)
  }, [session, tool])
  // Picking a tool, by hand or by following, leaves the connection details.
  const details = useDetails((s) => !!s[session])
  const [shown, setShown] = useState(tool)
  if (shown !== tool) {
    setShown(tool)
    if (details) hideConnection(session)
  }
  // Escape puts a drawer away from anywhere in the window, unless something else took the key.
  useEffect(() => {
    if (!drawer) return
    const away = (e: KeyboardEvent) => e.key === 'Escape' && !e.defaultPrevented && closePane(session)
    window.addEventListener('keydown', away)
    return () => window.removeEventListener('keydown', away)
  }, [drawer, session])

  const away = useElsewhere((s) => isElsewhere(s, session, tool))
  const name = tools.get(tool)?.label ?? tool

  const resize = (value: number) => {
    setSessionPaneWidth(session, value)
    // Also what a session without its own width gets.
    setPaneWidth(value)
  }
  // What the person does in the tool keeps the pane where it is.
  const takeOver = () => pauseFollowing(session)

  return (
    <>
      {!max && !drawer && (
        <div role="region" aria-label="Pane width" className="contents">
          <Splitter side="right" value={width} {...PANE} max={Math.min(PANE.max, Math.round(window.innerWidth * 0.6))} step={16} onChange={resize} onReset={() => resize(PANE.usual)} label="Resize the pane" />
        </div>
      )}
      <aside
        aria-label="Session tools"
        className={cn('relative flex h-full min-w-0 flex-col', max || drawer ? 'flex-1' : 'border-l border-border', drawer && !phone && 'border-l border-border')}
        style={(max || drawer ? {} : { width, maxWidth: '60vw' }) as CSSProperties}
        onKeyDown={(e) => {
          if (e.key !== 'Escape' || !max || e.defaultPrevented) return
          e.stopPropagation()
          setMaximized(session, false)
        }}
      >
        {details ? (
          <Suspense>
            <ConnectionView session={session} />
          </Suspense>
        ) : (
          <>
        {/* In the IDE the pane is under the session's bar, not beside it. */}
        <ViewBar border className={cn('[--bar-pad:8px]', ide && !max && 'h-head! pt-0!')}>
          <TabStrip session={session} tool={tool} onPick={takeOver} />
          {platform().has.newWindow && DETACHABLE.has(tool) && !away && <IconButton icon={ExternalLink} label="Move to window" onClick={() => void detach(session, tool).catch(failed("Couldn't open the window"))} />}
          {/* The IDE's files have the row (Ide.tsx); a maximized pane covers them. */}
          {(!ide || max) && <ResumeButton session={session} />}
          {/* On a phone it has the whole page already. */}
          {!phone && <IconButton icon={max ? Minimize2 : Maximize2} label={max ? 'Collapse' : 'Expand'} shortcut={max ? keyCaps('Escape') : undefined} onClick={() => setMaximized(session, !max)} />}
          <IconButton icon={X} label="Close the pane" onClick={() => closePane(session)} />
        </ViewBar>
        <div className="flex min-h-0 flex-1 flex-col *:last:min-h-0 *:last:flex-1" onPointerDownCapture={takeOver} onKeyDownCapture={takeOver} onWheelCapture={takeOver}>
          {away ? (
            <EmptyState
              className="h-full"
              title={`This session's ${name} is in another window`}
              action={
                <span className="flex gap-2">
                  <Button size="sm" onClick={() => showElsewhere(session, tool)}>
                    Show {name}
                  </Button>
                  <Button size="sm" onClick={() => bringBack(session, tool)}>
                    Return {name}
                  </Button>
                </span>
              }
            />
          ) : (
            <>
              {tool === 'agents' && <Slot name="pane.agents" session={session} />}
              <div>
                <Suspense>{Tool && <Tool key={session} session={session} />}</Suspense>
              </div>
            </>
          )}
        </div>
          </>
        )}
      </aside>
    </>
  )
}
