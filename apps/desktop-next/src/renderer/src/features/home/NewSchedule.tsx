import { CalendarClock } from 'lucide-react'
import { useState } from 'react'
import { Composer, filesOf, StartBox } from '@/features/composer'
import { Gauge, LowPlan, type Paying } from '@/features/gauge'
import { LocalBanner } from '@/features/local-banner'
import { useAgents } from '@/models/agents'
import { useConnection } from '@/models/connection'
import { readDraft, writeDraft } from '@/models/drafts'
import { focusComposer } from '@/models/ide'
import { replaceRoute } from '@/models/navigation'
import { notify } from '@/models/notices'
import { Slot } from '@/models/registry/Slot'
import { useSchedules } from '@/models/schedules'
import { useLists } from '@/models/sessions'
import { useWorkspace } from '@/models/sessions/noProject'
import { startWords } from '@/models/sessions/starting'
import { useSaysProject } from '@/models/workbench/place'
import { modelName } from '@/lib/format'
import { EmptyState, Icon, Pills } from '@/ui'
import { StartHead } from '@/ui/StartHead'
import { AgentChip, LooksUp, ProjectChip } from './Chips'
import { readBegin } from './index'
import { Refused } from './Refused'
import { asSchedule, EXAMPLES, planFirst, SCHEDULE } from './schedule'
import { changed, type Intent, lastWorkedIn, NONE, opensWith, useLastProject } from './start'
import { useStart } from './startWith'

/** The conversation reads and drafts: it needs no worktree. Each run gets one. */
const HERE: Intent = { where: { kind: 'local' }, worktree: false }

/**
 * A new schedule, by talking: the agent of a session on this computer drafts it, asks back what it misses, and shows it
 * to turn on (features/session, AskedSchedule). A schedule runs in a project's folder here, so only those are listed.
 */
export function NewSchedule({ project: asked }: { project?: string }) {
  const none = useSchedules((s) => s.on === false)
  const all = useLists((s) => s.projects)
  const loaded = useLists((s) => s.loaded.local && s.projectsIn.local)
  const workspace = useWorkspace((s) => s.id)
  const projects = all.filter(({ id, server }) => server === 'local' && id !== workspace)
  const [last] = useLastProject()
  // Looked up once, so that no session at work changes the choice meanwhile.
  const [recent, setRecent] = useState<string>()
  if (recent === undefined && loaded) setRecent(lastWorkedIn([...useLists.getState().sessions.values()].filter(({ server }) => server === 'local')) ?? '')
  const project = loaded ? opensWith({ projects, asked, last: last === NONE ? '' : last, recent, loading: false }).project : undefined
  useSaysProject(project)
  const [{ of, ...picked }, setPicked] = useState<Intent & { of?: string }>(HERE)
  const own = of === project?.id ? picked : HERE
  const agents = useAgents((s) => s.agents)
  const plan = planFirst(useStart(project, own).data, agents)
  const chosen = plan ? { ...own, ...plan } : own
  const choose = (change: Intent) => {
    // It takes a message and a folder, and has no tools of the app to add a schedule with.
    if (change.own) return void notify("This agent can't add schedules. Pick another one.", { tone: 'error' })
    setPicked({ ...changed(own, change), of: project?.id })
  }
  const start = useStart(project, chosen)
  const broken = useConnection((s) => (s.problem ? "Nexus couldn't start on this computer." : s.state === 'update-waits' ? 'Nexus has to update first.' : undefined))
  const why = broken ?? (!loaded ? 'Your projects are still loading.' : !project ? 'Choose a project.' : start.error ? startWords(start.error, 'local') : undefined)

  const paying: Paying | undefined = project && start.data && { agent: start.data.start.agent.value, here: true, provider: start.data.start.provider.value, account: chosen.account?.id, model: start.data.start.model.value, checking: false }

  async function send(words: string): Promise<boolean> {
    if (!project) return false
    const known = start.data && !start.isPlaceholderData ? start.data : undefined
    const shows = start.data?.start
    const { begin, warm } = await readBegin()
    await warm().catch(() => {})
    begin(
      { text: asSchedule(words), server: 'local', cloud: false, project: project.id, agent: shows?.agent.value, model: shows?.model.value, look: shows && { model: start.data!.choices.model.find(({ value }) => value === shows.model.value)?.name ?? (shows.model.value ? modelName(shows.model.value) : undefined) } },
      { way: 'project', project: { id: project.id, server: 'local' }, none: false, chosen, byPlan: false, personal: false, words, from: SCHEDULE },
      { box: SCHEDULE, seen: { start: known } },
    )
    return true
  }

  if (none) return <EmptyState page className="m-auto" icon={CalendarClock} title="Schedules run on your computer" description="Open the newest Nexus app there to add one." />
  return (
    <div className="scroll-y relative flex min-h-0 flex-1 flex-col">
      <StartHead mark={<Icon icon={CalendarClock} size={28} className="text-foreground" />} name="What should I do, and when?" />
      <div className="mx-auto flex w-full max-w-[calc(var(--spacing-lane)+48px)] flex-col px-6 pb-12 phone:px-3 phone:pb-0">
        <StartBox>
          <Composer
            draft={SCHEDULE}
            blocked={!!why}
            why={why}
            placeholder="Say what and when"
            onSend={send}
            where={<ProjectChip must project={project} unnamed={!loaded && !broken} projects={projects} onPick={(id) => replaceRoute('new-schedule', { project: id })} />}
          >
            {project && !(start.error && !start.data) ? <><AgentChip start={start.data} onChoose={choose} project={project} named={chosen.account?.id} />{paying && <Gauge {...paying} />}</> : !loaded && !broken && <LooksUp />}
          </Composer>
        </StartBox>
        {project && start.data && (
          // Before the first message of a folder: whether its own agent settings may load.
          <div key={project.id} className="mt-2 empty:hidden">
            <Slot name="home.setup" project={project.id} agent={start.data.start.agent.value ?? 'claude'} />
          </div>
        )}
        {start.error && !broken && <Refused error={start.error} words={startWords(start.error, 'local')} chosen={of === project?.id ? picked : {}} onChoose={choose} onReset={() => setPicked(HERE)} onRetry={() => void start.refetch()} />}
        <Pills className="mt-4">
          <LocalBanner />
          {paying && <LowPlan {...paying} onlyOut />}
        </Pills>
        <div role="group" aria-label="Examples" className="mt-4 flex max-w-full flex-col items-start px-1">
          {EXAMPLES.map((line) => (
            <button
              key={line}
              type="button"
              // What the person typed stays: an example goes only into an empty box.
              onClick={() => (!readDraft(SCHEDULE).trim() || (EXAMPLES as readonly string[]).includes(readDraft(SCHEDULE))) && !filesOf(SCHEDULE).length ? (writeDraft(SCHEDULE, line), focusComposer()) : focusComposer()}
              className="focus-ring transition-state min-h-8 rounded-control px-2 py-1 text-left text-sm text-pretty text-muted-foreground hover:bg-hover hover:text-foreground"
            >
              {line}
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}
