import { useQuery } from '@tanstack/react-query'
import { History } from 'lucide-react'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { useNexusPaused } from '@/models/nexusState'
import { now } from '@/services/core'
import { useTick } from '@/lib/useTick'
import { Button, ListRow, StatusMark } from '@/ui'
import { runsQuery, useBots } from './api'
import { NewBotCard } from './page/NewBotCard'
import { RunButton } from './page/RunButton'
import { useNewBots } from './page/setup'
import { markOf, outcomeOf, whenOf } from './rules/history'
import { live, sessionOf } from './rules/runs'
import { recentNewBots } from './rules/setup'

/** What the Nexus page shows of Nexus as a bot, as the website's page of it does: its newest runs, and Run now. */
export function NexusRuns() {
  const { features } = useAccess()
  const nexus = useBots(features.bots).data?.find((bot) => bot.nexus)
  const read = useQuery({ ...runsQuery(nexus?.id ?? ''), enabled: !!nexus })
  const runs = read.data
  const paused = useNexusPaused()
  // The bots that Nexus proposed wait here for the person's answer, and so do those that name no bot they came from.
  const all = useNewBots(!!runs?.some(live))
  useTick(60_000)
  if (!nexus || (!runs && !read.isError)) return null
  const at = now()
  const proposed = recentNewBots(all ?? [], at).filter(({ from }) => !from || from === nexus.id)
  return (
    <>
      {proposed.length > 0 && (
        <section aria-label="Proposed bots" className="flex animate-fade flex-col pb-4">
          {proposed.map((one) => (
            <NewBotCard key={one.id} proposal={one} />
          ))}
        </section>
      )}
      <section aria-label="Runs" className="flex animate-fade flex-col gap-1.5">
        <header className="flex items-center gap-3 px-2">
          <h2 className="flex-1 text-sm font-semibold text-muted-foreground">Runs</h2>
          {runs && <RunButton bot={nexus} held={paused ? 'Resume Nexus to run it.' : undefined} />}
        </header>
        {!runs && (
          <div className="flex items-center gap-2 px-2 text-sm">
            Couldn&apos;t load runs.
            <Button size="sm" loading={read.isFetching} onClick={() => void read.refetch()}>
              Try again
            </Button>
          </div>
        )}
        {runs?.length === 0 && <p className="px-2 text-sm text-muted-foreground">No runs yet.</p>}
        <div className="flex flex-col">
          {runs?.map((run) => {
            const [mark] = markOf(run)
            const session = sessionOf(run)
            const trailing = <span className="text-xs text-faint tabular-nums">{whenOf(run.queuedAt, at)}</span>
            return (
              <ListRow
                key={run.id}
                icon={History}
                label={outcomeOf(run).text}
                disabled={!session}
                className="disabled:pointer-events-none disabled:opacity-100"
                onClick={session ? () => navigate('session', { session }) : undefined}
                trailing={mark === 'running' || mark === 'failed' || mark === 'you' ? <span className="flex items-center gap-2"><StatusMark mark={mark} />{trailing}</span> : trailing}
              />
            )
          })}
        </div>
      </section>
    </>
  )
}
