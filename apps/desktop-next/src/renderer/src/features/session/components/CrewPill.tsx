import { useMemo } from 'react'
import { openTool } from '@/models/pane'
import { useFamily, useLive, useSessionRow, useWhole } from '@/models/sessions'
import { Button, Spinner, StatusMark } from '@/ui'
import { type AgentNode, crewTree, flat, pillWords } from '../crewTree'
import { crewOf, live } from '../subsessions'

/** `whole`: all that ever worked for the session, and how many steps it took. Else what works now, which the last part has. */
export function useCrewTree(session: string, whole = false): AgentNode | undefined {
  const row = useSessionRow(session)
  const rows = useLive(session, (s) => s.settled)
  const family = useFamily(session)
  const counted = useWhole(session, whole) === 'whole'
  return useMemo(() => {
    const root = row && crewTree(row, rows, family)
    return root && { ...root, steps: counted ? root.steps : undefined }
  }, [row, rows, family, counted])
}

/** What works for the session right now, and how many of them wait for the person. It opens the Agents tab. */
export function CrewPill({ session, slim }: { session: string; slim?: boolean }) {
  const root = useCrewTree(session)
  const work = useSessionRow(session)?.background?.work ?? []
  const below = (root ? flat(root).slice(1) : []).filter((node) => live(node.state))
  const needs = below.filter((node) => node.state === 'needs').length
  const words = pillWords(below.length - needs, work)
  if (!words && !needs) return null
  const running = below.length - needs + work.filter((one) => one.kind === 'shell' && one.waits).length
  return (
    <Button size="sm" variant="ghost" className="shrink-0 px-1.5!" title={slim ? words : undefined} onClick={() => openTool(session, 'agents')}>
      {words ? <Spinner size={13} /> : <StatusMark mark="you" />}
      {/* `slim`: in the session's bar, which is narrow beside a wide pane. There it says the count and keeps its words for the screen reader. */}
      {slim && words ? (
        <>
          <span className="@max-[560px]:sr-only">{words}</span>
          <span aria-hidden className="hidden tabular-nums @max-[560px]:inline">{running}</span>
        </>
      ) : (
        words
      )}
      {needs > 0 && <span className="text-waiting">{words ? `${needs} ${needs === 1 ? 'needs' : 'need'} input` : needs === 1 ? '1 agent needs input' : `${needs} agents need input`}</span>}
    </Button>
  )
}

/** In the session's bar, unless the line over the message box says it, with its Stop. */
export function CrewInBar({ session }: { session: string }) {
  const row = useSessionRow(session)
  const family = useFamily(session, true)
  const below = useMemo(() => !!row && crewOf(row, family).stop.length > 0, [row, family])
  return below ? null : <CrewPill session={session} slim />
}
