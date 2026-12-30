import { useQuery } from '@tanstack/react-query'
import { hasKey } from '@/lib/payers'
import { Cloud } from 'lucide-react'
import { Suspense, useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { useCopy, usePlaceChoice, localStart } from '@/models/copies'
import { ArtBehind, BackgroundButton } from '@/features/backgrounds'
import { Chip, Composer, filesOf, StartBox, ownerAndName, OWN_NO_FILES, type ProjectFiles, sendBox, useFiles } from '@/features/composer'
import { OpenEditor, ProjectChips } from '@/features/ide'
import { backendOf, IncognitoHero, IncognitoNote, IncognitoPage, IncognitoToggle, SAYS, startChat, useOffer } from '@/features/incognito'
import { Gauge, LowPlan, type Paying } from '@/features/gauge'
import { LocalBanner, MissesInstalled } from '@/features/local-banner'
import { NeedsAccount } from '@/features/needs-account'
import { CloudNotYet, useCloudNotYet, useOffline } from '@/features/safety'
import { useAccess } from '@/models/access'
import { useSignedIn, useStanding } from '@/models/account'
import { useCloudToo } from '@/models/cloudPlans'
import { readDraft } from '@/models/drafts'
import { useConnection, useLocalReady, useNotAllowed } from '@/models/connection'
import { focusComposer } from '@/models/ide'
import { navigate, replaceRoute } from '@/models/navigation'
import { idle, part } from '@/models/registry'
import { notify } from '@/models/notices'
import { readProjects, useLists, useSaved } from '@/models/sessions'
import { modelName } from '@/lib/format'
import { platform } from '@/services/platform'
import { pickRepository, repoGoes, usePickedRepository } from '@/models/repositories'
import { Slot } from '@/models/registry/Slot'
import { makeWorkspace, useWorkspace } from '@/models/sessions/noProject'
import { CLOUD_ALONE } from '@/models/sessions/place'
import { usePhone } from '@/models/settings'
import { useSaysProject } from '@/models/workbench/place'
import { core } from '@/services/core'
import { LogoMark, Pills, Turning } from '@/ui'
import { draw } from '@/ui/motion'
import { AgentChip, LooksUp, PlaceChip, ProjectChip, providerOn, SectionChip } from './Chips'
import type { LinkedRepo } from '@shared/rest/projects'
import { NoProjectPlace } from './NoProject'
import { Recents } from './Recents'
import { useCloudNotes } from '@/models/sessions/cloudNotes'
import { PlanHint, Starters } from './Starters'
import { changed, choicesFor, forgetChoices, type Intent, keepLast, keepShown, lastWorkedIn, NONE, opensWith, savedNow, savedProject, useChosen, useLastProject, usePicked, waiting } from './start'
import { ACCESS, NotSeen, ownMachine, sawPayer, usePay, usePlanQuestion, useStart } from './startWith'
import type { begin as Begin } from './begin'
import { readBegin } from './index'
import { OWN } from '@/models/ownAgents'
import { planTakesFiles } from './planFiles'
import { useReadyMachine } from './readyMachine'
import { NO_BRANCH, NO_FILES, SEE_FILES } from './words'
import { startWords, useRefused } from '@/models/sessions/starting'

const MissingCopy = part(() => import('./MissingCopy').then((m) => m.MissingCopy))
const WorktreeOffer = part(() => import('./ChooseCopy').then((m) => m.WorktreeOffer))
const ChooseCopy = part(() => import('./ChooseCopy').then((m) => m.ChooseCopy))
const CloudNeeds = part(() => import('./CloudNeeds').then((m) => m.CloudNeeds))
const ConnectToStart = part(() => import('./ConnectToStart').then((m) => m.ConnectToStart))
const Refused = part(() => import('./Refused').then((m) => m.Refused))
const Waits = part(() => import('./Refused').then((m) => m.Waits))
const OwnPlanHint = part(() => import('./OwnPlanHint').then((m) => m.OwnPlanHint))
const RunHere = part(() => import('./RunHere').then((m) => m.RunHere))
const NotesGo = part(() => import('./NotesGo').then((m) => m.NotesGo))
const CloudOffer = part(() => import('./CloudOffer').then((m) => m.CloudOffer))
/** A server without this feature takes no files with the first message of a session, whoever pays. */
const takesFiles = () => core('cloud').hello()?.features?.includes('noProject') ?? true
// Only a start that is made again needs it.
const onceMore = () => import('@/models/sessions/startAgain')
/** Not in the first load. It is there before anybody has typed something; a send before that waits for it. */
let starter: typeof Begin | undefined
const readStarter = () => readBegin().then(async ({ begin, warm }) => (await warm().catch(() => {}), (starter = begin)))
const begin = (...args: Parameters<typeof Begin>): true | Promise<true> => (starter ? (starter(...args), true) : readStarter().then((go) => (go(...args), true)))
/** Another choice makes the next send a start of its own. */
const forgetAgain = () => void onceMore().then((m) => m.keepAgain(undefined), () => {})
const PLACEHOLDER = 'Build anything, / for skills, @ for context'

/** A new session: what to build, in which project, where, and with which agent. */
export function Home({ project: asked }: { project?: string }) {
  const all = useLists((s) => s.projects)
  // A computer whose service cannot come up has no list to wait for: the line under the box says what is wrong.
  const coming = useConnection((s) => s.state === 'starting' || s.state === 'ready')
  // Without Nexus's cloud its list never comes: nothing waits for it, and this computer goes on.
  const away = useOffline()
  const loading = useLists((s) => !s.failed.local && !s.failed.cloud && ((!(s.loaded.cloud && s.projectsIn.cloud) && !away) || (platform().has.localEngine && coming && !(s.loaded.local && s.projectsIn.local))))
  // The empty workspace is where "No project" runs, not a project to pick.
  const workspace = useWorkspace((s) => s.id)
  const projects = all.filter(({ id }) => id !== workspace)
  const [last, setLast] = useLastProject()
  // A project that is gone, or that another organization has, does not count.
  // With none picked before: where they worked last, looked up once, so that no session at work changes it meanwhile.
  const [recent, setRecent] = useState<string>()
  // A list that did not come in time may still: until then where they worked last is a guess.
  const whole = useLists((s) => (!s.failed.local || !coming) && (!s.failed.cloud || away))
  const [guessed, setGuessed] = useState(false)
  // An Enter before the lists are in is not lost: it goes when they are in and the tray's own answer is, if nothing of it changed.
  const [early, setEarly] = useState<{ project?: string; words: string; saw: Parameters<typeof sawPayer>[0]; look?: true }>()
  /** Such a message, and only the lists say where to: it follows a better guess. */
  const open = !!early && !asked && last === ''
  // Before the lists are in: the one that it will be, by what was there in the last run. A send waits for the list (`unsure`).
  const saved = savedNow(useSaved())
  if (!loading && (recent === undefined || (guessed && whole && open))) {
    setRecent(lastWorkedIn(useLists.getState().sessions.values(), savedProject(saved, asked, last)?.id) ?? '')
    setGuessed(!whole)
  }
  const before = loading ? savedProject(saved, asked, last) : undefined
  const { project: listed, comes, unsure: unlisted } = opensWith({ projects, asked, last, before: before?.id, recent, loading })
  // A repository that has no project yet stays the choice until the session is sent, which makes one.
  const kept = usePickedRepository()
  const madeOf = projects.find(({ id }) => id === kept?.project)
  const repo = asked || madeOf ? undefined : kept
  const picked = repo ? undefined : ((!asked && madeOf) || listed)
  const none = !picked && !repo
  useSaysProject(picked)
  useEffect(() => {
    if (!loading && !asked) keepShown(picked)
    // The list makes its rows again while agents work.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loading, asked, picked?.id, picked?.name])
  const local = platform().has.localEngine
  const signedIn = useSignedIn() !== null
  const standing = useStanding()
  const without = standing === 'none'
  const notYet = !!useCloudNotYet()
  /** They reached for the cloud without an account, or in an organization it does not take. The session stays on this computer meanwhile. */
  const phone = usePhone()
  const [reached, setReached] = useState(false)
  const { section, cloud: wantsCloud } = usePicked()
  const inCloud = none && signedIn && ((wantsCloud && !notYet) || (!local && !comes))
  // For the cloud a project is only its repositories: agents, models and billing are the same in every one. So another one
  // tells what there is to pick, and a project that nobody may need is not made for that.
  const like = repo && projects.find(({ server }) => server === 'cloud')
  const { visible, aliases, candidates } = useLists((s) => s.joined)
  const group = visible.find(({ id }) => id === aliases.get(picked?.id ?? '')) ?? picked
  const key = group?.id ?? ''
  const folders = candidates.get(key) ?? []
  const copy = useCopy((s) => s[key])
  const place = usePlaceChoice((s) => s[key])
  const canDownload = local && group?.server === 'cloud' && !!core('local').hello()?.features?.includes('cloudClones')
  const split = folders.length > 0 || canDownload
  const target = localStart(folders, copy, place ?? picked?.server, !!folders.length && (away || notYet), aliases.get(folders[0]?.id ?? '') === key)
  const askCopy = split && target.ask
  const missing = askCopy && !folders.length
  const project = repo ? like : (split ? target.folder ?? group : picked) ?? (inCloud ? CLOUD_ALONE : all.find(({ id }) => id === workspace))
  const intent = choicesFor(useChosen(), picked?.id)
  const chosen: Intent = split && (folders.length || place) ? { ...intent, where: { kind: target.local ? 'local' : 'cloud' } } : picked?.server === 'local' && place && !away && !notYet && signedIn ? { ...intent, where: intent.where ?? { kind: place } } : intent
  const setChosen = (next: Intent) => useChosen.setState({ ...next, of: picked?.id }, true)
  // With no project at all the page opens as if "No project" was picked: its folder is there, so the agent's choices are too.
  const ready = useLocalReady()
  const notAllowed = useNotAllowed()
  const made = useRef(false)
  const bare = none && local && ready && !loading && !inCloud && !workspace && all.length === 0
  useEffect(() => {
    if (!bare || made.current) return
    made.current = true
    void makeWorkspace()
  }, [bare])
  // Who types at once does not wait for a quiet moment.
  useEffect(() => {
    const read = () => void readStarter().catch(() => {})
    window.addEventListener('keydown', read, { once: true, capture: true })
    void idle().then(read)
    return () => window.removeEventListener('keydown', read, { capture: true })
  }, [])
  // The engine has no watch on its projects: one that an agent or another app added is read now.
  useEffect(() => void readProjects(), [])
  const { refused } = useRefused()
  // A project in the cloud cannot be asked about while the cloud is out of reach.
  const cut = !askCopy && (away || notYet) && (inCloud || !!repo || project?.server === 'cloud')
  const awaited = none && !inCloud ? before : undefined
  // Nothing says yet which project it is, and "No project" would be wrong.
  const unnamed = none && loading && !awaited && !inCloud && (asked ?? last) !== NONE
  const start = useStart(cut ? undefined : (askCopy && !missing ? folders[0] : project ?? awaited), missing ? {} : chosen, !!project)
  const byPlan = !askCopy && (!!repo || project?.server === 'cloud')
  const pay = usePay(byPlan && ownMachine(start.data), start.data?.start.agent.value, chosen.plan)
  const cloudToo = useCloudToo((s) => s.agents)
  const offers = pay?.kind === 'connect' || (pay?.kind === 'nexus' && !pay.untaken) ? cloudToo.find((agent) => agent === start.data?.start.agent.value) : undefined
  const toStart = usePlanQuestion((s) => s.now)
  // A start on the person's own plan takes none yet.
  const goes = useCloudNotes(byPlan && !inCloud && !cut && start.data?.start.where.value.kind === 'cloud' && (!pay || pay.kind === 'nexus') ? { project: project?.id, name: repo?.name } : undefined)
  // Another choice ends the question: it was about the start that was on the screen.
  const onScreen = JSON.stringify([picked?.id ?? repo?.key, inCloud, chosen])
  const [asksAbout, setAsksAbout] = useState<{ of: typeof toStart; screen: string }>()
  if (toStart && asksAbout?.of !== toStart) setAsksAbout({ of: toStart, screen: onScreen })
  const stale = !!toStart && asksAbout?.of === toStart && asksAbout.screen !== onScreen && !loading
  useEffect(() => void (stale && usePlanQuestion.setState({ now: undefined })), [stale])
  // The last project is not in the list, because only the cloud has it: the person is told where a send goes instead.
  const elsewhere = !repo && (away || notYet) && local && !inCloud && last !== NONE && last !== '' && !projects.some(({ id }) => id === last)
  const cloudWords = cut && !notYet
    ? `Nexus's cloud can't be reached. ${local ? 'Pick a project on this computer, or “No project” here, to start now.' : 'You can send when the connection is back.'}`
    : elsewhere
      ? `Your last project isn't available. This session starts in ${picked?.name ?? 'no project'}, on this computer.`
      : undefined
  // A start that was refused stays said until the person changes something.
  const stopped = refused ?? start.error
  const setRefused = (refused?: Error) => useRefused.setState({ refused })
  const nowhere = none && !local && !signedIn && standing !== 'checking'
  // Until the lists are in, the project may not be known yet, or not be the one the person had last: a send would start elsewhere.
  const unsure = unlisted && !(repo && start.data)
  const tray = { agent: start.data?.start.agent.value, pay }
  const read = !project || !!start.error || (!!start.data && !start.isPlaceholderData && pay?.kind !== 'reading')
  const waits = !!early && !early.look
  /** Who pays now is not what the tray showed at that Enter. */
  const unseen = useRef(false)
  useEffect(() => {
    // Another Enter meanwhile sends it to the project that shows by then.
    if (!early || early.look || unsure || !read) return
    const next = waiting(early.project, picked?.id, { projects, asked, last, recent, loading, whole })
    if (next === 'waits') return
    let over = false
    void Promise.resolve().then(() => {
      if (over) return
      const same = early.words === readDraft('home')
      // The box takes it only once it no longer waits.
      const goes = next === 'goes'
      flushSync(() => setEarly(same && !goes ? { ...early, look: true } : undefined))
      if (!same || !goes) return
      unseen.current = !sawPayer(early.saw, tray, undefined)
      void Promise.resolve(sendBox('home')).finally(() => (unseen.current = false))
    })
    return () => void (over = true)
    // `tray` and the lists are those of the draw in which all of it is read.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [early, unsure, read, picked?.id, recent, whole, loading])
  const looks = !!early?.look && early.words === readDraft('home')
  // The engine did not start, and the send would run here. The card below says why.
  const broken = useConnection((s) => (s.problem ? "Nexus couldn't start on this computer." : s.state === 'update-waits' ? 'Nexus has to update first.' : undefined))
  const dead = !!broken && local && !inCloud && !repo && (project?.server ?? 'local') === 'local'
  // Said before a send, and never after it.
  const attached = useFiles('home').length > 0
  const plans = pay?.kind === 'plan' || pay?.kind === 'connect'
  const own = chosen.own
  const keyed = hasKey(useQuery({ ...ACCESS, enabled: plans && attached, retry: false }).data, start.data?.start.agent.value ?? '') !== false
  const cannot = own && attached ? OWN_NO_FILES : plans && (chosen.base || chosen.review) ? NO_BRANCH : attached && plans && !planTakesFiles() ? `${NO_FILES} ${takesFiles() && keyed ? 'Remove them, or pick Nexus next to the model.' : 'Remove them to send.'}` : attached && byPlan && ownMachine(start.data) && !takesFiles() ? "A new cloud session can't take files yet. Remove them to send." : undefined
  /** Its first message goes to the cloud, wherever the project is. */
  const toCloud = !askCopy && !own && (inCloud || !!repo || (start.data ? start.data.start.where.value.kind !== 'local' : project?.server === 'cloud'))
  // The server starts the machine while they type. Not for a choice that is still to be read or answered.
  const settled = toCloud && byPlan && !cut && !repo && !unsure && !!start.data && !start.isPlaceholderData && !chosen.base && !chosen.review && project?.server === 'cloud'
  useReadyMachine(settled && (!pay || pay.kind === 'plan' || pay.kind === 'nexus') ? { project: none ? undefined : project!.id, onPlan: pay?.kind === 'plan' } : undefined)
  /** The project's folder on this computer, whose files "@" finds before the session: a cloud project's is its copy here. */
  const copyHere = group?.server === 'cloud' ? (target.folder ?? folders.find(({ id }) => id === copy) ?? folders[0]) : group?.server === 'local' ? group : undefined
  // Only clones of the repositories count: a cloud session has those alone.
  const projectFiles: ProjectFiles | undefined = local && group && !repo ? { project: copyHere?.id, repositories: group.server === 'cloud' || toCloud ? ownerAndName(group.repositories) : [], cloud: toCloud } : undefined
  const { personal } = useAccess()
  const why = askCopy ? 'Choose a folder for this project.' : dead ? broken : cut ? (notYet ? "You can't start cloud sessions here yet." : "Nexus's cloud can't be reached.") : nowhere ? 'Sign in to start a session with no project.' : waits ? 'Your message goes as soon as your projects have loaded.' : unsure ? 'Your projects are still loading.' : start.error ? startWords(start.error, project?.server ?? 'cloud') : cannot
  /** The reason that nothing else under the box says. */
  const said = looks ? `Your message wasn't sent yet: your projects have loaded, and this session would now start in ${picked?.name ?? 'no project'}.` : waits || (!start.error && why && (why === cannot || nowhere)) ? why : undefined
  /** What to do next: a press that sends nothing draws the eye to it. */
  const steps = useRef<HTMLDivElement>(null)
  // With no project in the cloud it is a chat, which the organization rules; elsewhere the session's engine says.
  const secret = useOffer({ chat: inCloud, server: repo ? 'cloud' : (project?.server ?? 'local'), signedIn, own: !!own })

  const pick = (id: string) => {
    // "No project" on this computer needs its folder before the agent's choices can be read.
    if (id === NONE && local && !workspace) void makeWorkspace()
    keepLast(id)
    setRefused(undefined)
    forgetAgain()
    setLast(id)
    forgetChoices({ section })
    if (asked) replaceRoute('home')
  }
  const pickRepo = (one: LinkedRepo) => {
    setRefused(undefined)
    forgetAgain()
    pickRepository(one)
    forgetChoices({ section })
    if (asked) replaceRoute('home')
  }
  const choose = (change: Intent) => {
    setRefused(undefined)
    forgetAgain()
    setChosen(changed(chosen, change))
  }

  const choosePlace = (change: Intent) => {
    const kind = change.where?.kind
    if ((split || picked?.server === 'local') && (kind === 'local' || kind === 'cloud') && !change.where?.machine) usePlaceChoice.put(key, kind === 'local' ? 'local' : 'cloud')
    setReached(false)
    choose(change)
  }
  const payWith = useCallback((plan: string) => useChosen.setState({ plan }), [])
  /** What the person answered to the question who pays. The words go with the next send, which follows at once. */
  const answered = useRef<{ login: string | null }>(undefined)
  const answer = useCallback((login: string | null | undefined) => {
    usePlanQuestion.setState({ now: undefined })
    if (login === undefined) return
    answered.current = { login }
    void sendBox('home').finally(() => (answered.current = undefined))
  }, [])
  const no = (words: string) => (notify(words, { tone: 'error' }), false)

  /** False: it did not start, and the words stay in the box. */
  function send(words: string): boolean | Promise<boolean> {
    if (askCopy) return false
    const files = filesOf('home')
    const lost = files.find(({ error, file }) => error && !file)
    if (lost) return no(`${lost.name}: ${lost.error}`)
    const common = { words, section }
    const text = words || SEE_FILES
    // What the tray shows is what starts. After a change that is not read yet, it is asked for behind the page.
    const known = start.data && !start.isPlaceholderData ? start.data : undefined
    const agent = (known ?? start.data)?.start.agent.value
    const login = answered.current?.login
    // Who pays is the person's to say, before anything starts.
    if (login === undefined && byPlan && agent && ownMachine(known) && ((pay?.kind === 'connect' && !pay.other) || pay?.kind === 'off')) {
      usePlanQuestion.setState({ now: { agent, off: pay.kind === 'off', plan: chosen.plan ?? undefined } })
      return false
    }
    if (own && project) {
      const sent = begin({ text, server: 'local', project: project.id, agent: OWN, look: { model: own.name } }, { way: 'project', project: { id: project.id, server: 'local' }, none, chosen: { own }, byPlan: false, personal, ...common }, { box: 'home' })
      keepLast(none ? NONE : project.id)
      setRefused(undefined)
      forgetChoices()
      return sent
    }
    // An incognito chat in the cloud is kept in its own view only (features/incognito).
    if (secret.on && inCloud) return (void startChat(words), true)
    const server = repo ? 'cloud' : (project?.server ?? 'local')
    const shows = start.data?.start
    const at = repo ? undefined : project && { id: project.id, server: project.server }
    const sent = begin(
      {
        text,
        server,
        cloud: shows ? shows.where.value.kind !== 'local' : server === 'cloud',
        machine: byPlan && (!start.data || ownMachine(start.data)),
        project: at?.id || repo?.project,
        agent,
        model: shows?.model.value,
        look: shows && { model: start.data!.choices.model.find(({ value }) => value === shows.model.value)?.name ?? (shows.model.value ? modelName(shows.model.value) : undefined), effort: start.data!.choices.effort.find(({ value }) => value === shows.effort.value)?.name },
      },
      { way: 'project', project: at, repo, none, chosen: secret.on ? { ...chosen, incognito: true } : chosen, byPlan, login, notes: goes?.repository, personal, ...common },
      { box: 'home', seen: { start: known, pay: unseen.current ? undefined : pay, said: refused instanceof NotSeen ? refused : undefined } },
    )
    if (at) keepLast(none ? NONE : at.id)
    if (at) keepShown(picked)
    setRefused(undefined)
    forgetChoices()
    return sent
  }

  /** Who would pay for a start on a project's agent. */
  const paying: Paying | undefined =
    !cut && project && start.data
      ? { agent: start.data.start.agent.value, here: project.server === 'local' && start.data.start.where.value.kind === 'local', provider: providerOn(start.data.start.agent.value, pay) ?? start.data.start.provider.value, account: chosen.account?.id, model: start.data.start.model.value, checking: pay?.kind === 'reading' || pay?.kind === 'unknown' }
      : undefined
  /** What runs it, for what incognito promises. */
  const backend = backendOf({ cloud: toCloud, provider: paying?.provider })
  /** The same words, in the project's folder here. A start that waits for a plan is not sent then. */
  const here = byPlan && platform().has.localEngine && picked && <RunHere key={key} project={key} onPick={(id) => (answer(undefined), split ? choosePlace({ where: { kind: 'local' } }) : pick(id))} />
  // On a phone what keeps it from starting stands over the message box: it comes into sight when it is said.
  useEffect(() => {
    const said = steps.current
    if (!phone || !said) return
    let was = said.offsetHeight
    const sees = new ResizeObserver(() => {
      if (said.offsetHeight > was) said.scrollIntoView({ block: 'end' })
      was = said.offsetHeight
    })
    sees.observe(said)
    return () => sees.disconnect()
  }, [phone])

  /** The other choices of where it runs. A phone has them behind one press. */
  const rest = (
    <>
      {none && !awaited && !unnamed && (local || notAllowed) && (signedIn || without) && <NoProjectPlace place={inCloud || notAllowed ? 'cloud' : 'here'} without={without} onPick={(place) => (setRefused(undefined), setChosen({}), setReached((without || notYet) && place === 'cloud'), !without && !(notYet && place === 'cloud') && usePicked.setState({ cloud: place === 'cloud' }))} />}
      {repo && !like && !cut && <Chip icon={Cloud}>Cloud</Chip>}
      {!cut && (!none || awaited || unnamed) && !own && !(repo && !like) && !(start.error && !start.data) && <PlaceChip start={start.data} onChoose={choosePlace} joined={split ? target.local ? 'local' : 'cloud' : undefined} onCloud={without || notYet ? () => setReached(true) : undefined} review={chosen.review ?? undefined} />}
      <SectionChip section={section} onPick={(section) => usePicked.setState({ section })} />
    </>
  )
  return (
    <>
      <ArtBehind />
      <ProjectChips end={phone && <BackgroundButton />} />
      <div className="scroll-y relative isolate flex min-h-0 flex-1 flex-col">
        <IncognitoPage offered={secret.shown}>
        {secret.shown && <div className="absolute top-3 right-4"><IncognitoToggle must={secret.must} /></div>}
        {/* The message box is in the middle of the window, a little above it as the eye likes: not it and the title together.
            It stays there: more lines, a word under it or a list go down from it and move nothing. */}
        <div className="h-[calc(45%-130px)] min-h-12 shrink-0 phone:hidden" />
        <div className="mx-auto flex w-full max-w-[calc(var(--spacing-lane)+48px)] flex-col px-6 pb-12 phone:grow phone:px-3 phone:pb-0">
          {/* At a cold start the page is there at once: the mark turns until the sidebar's lists are in. */}
          {secret.on ? <IncognitoHero backend={backend} chat={inCloud} /> : (
          <div data-title className="flex flex-col phone:grow phone:justify-center phone:py-6">
          <Turning turn={loading ? 'animate-spin' : ''} className="self-center text-foreground"><LogoMark className="size-8" /></Turning>
          <h1 className="mt-2 mb-5 text-center text-lg text-foreground phone:mb-0">What should we build?</h1>
          </div>
          )}
          <StartBox>
          <Composer draft="home" cloud={toCloud && !cannot} projectFiles={projectFiles} blocked={askCopy || cut || nowhere || unsure || waits || dead || !!start.error || !!cannot} why={why} quiet onBlocked={() => ((unsure || waits) && !dead && !cut ? setEarly({ project: (picked ?? awaited)?.id, words: readDraft('home'), saw: tray }) : steps.current?.querySelectorAll('[data-step]').forEach(draw))} placeholder={secret.on ? SAYS.ask : PLACEHOLDER} brief={secret.on ? SAYS.ask : 'Build anything'} onSend={send} where={
            <>
              <ProjectChip project={group ?? awaited} unnamed={unnamed} projects={visible.filter(({ id }) => id !== workspace)} onPick={pick} onRepo={pickRepo} goes={repoGoes(signedIn, notYet, local)} repo={repo} />
              {!phone && rest}
            </>
          } rest={<>{rest}<OpenEditor /></>}>
            {!cut && (project ?? awaited) && !(start.error && !start.data) && <><AgentChip start={start.data} onChoose={choose} project={(askCopy && !missing ? folders[0] : project ?? awaited)!} pay={pay} named={chosen.account?.id} own={own} />{paying && !own && <Gauge {...paying} />}</>}{unnamed && !cut && <LooksUp />}
          </Composer>
          </StartBox>
          {secret.on && <IncognitoNote backend={backend} />}
          <div ref={steps} className="phone:order-1 phone:scroll-mb-40 phone:pb-1">
          <div data-step className="rounded-lg empty:hidden">
          {missing && <Suspense><MissingCopy key={key} project={key} cloud={() => choosePlace({ where: { kind: 'cloud' } })} /></Suspense>}
          {project?.server === 'local' && !askCopy && !none && start.data?.start.where.value.kind === 'local' && !start.data.start.worktree.value && start.data.choices.worktree.includes(true) && (
            <Suspense><WorktreeOffer folder={project.id} choose={() => choose({ worktree: true })} /></Suspense>
          )}
          {askCopy && !missing && <Suspense><ChooseCopy name={group!.name} project={key} folders={folders} /></Suspense>}
          </div>
          <div data-step className="rounded-lg empty:hidden">
          {(reached || cut || (none && wantsCloud)) && <CloudNotYet look="line" />}
          </div>
          {reached && without && <NeedsAccount what="cloud" look="line" className="mt-2" onClose={() => (setReached(false), focusComposer())} onSignedIn={() => none && usePicked.setState({ cloud: true })} />}
          {project && picked && !askCopy && !inCloud && start.data?.start.where.value.kind === 'local' && (
            // Before the first message of a folder: whether its own agent settings may load.
            <div key={project.id} className="mt-2 empty:hidden">
              <Slot name="home.setup" project={project.id} agent={start.data.start.agent.value ?? 'claude'} />
            </div>
          )}
          {paying && (
            <Pills className="mt-2">
              <LowPlan {...paying} onlyOut />
            </Pills>
          )}
          {/* Each waits in its own place. Without it the page is hidden while one loads, and what is typed goes nowhere. */}
          <div data-step className="rounded-lg empty:hidden">
          <Suspense>{toStart ? <ConnectToStart {...toStart} answer={answer} here={here} /> : offers && <CloudOffer key={offers} agent={offers} onLogin={payWith} />}</Suspense>
          <Suspense>{byPlan && ownMachine(start.data) && !toStart && !offers && !cut && <CloudNeeds key={picked?.id ?? repo?.key ?? NONE} project={picked?.id} none={none} here={here} plan={pay?.kind === 'connect' && !pay.other ? start.data?.start.agent.value ?? undefined : undefined} />}</Suspense>
          </div>
          <Suspense>{goes && !cannot && <NotesGo {...goes} />}</Suspense>
          <div data-step className="rounded-lg empty:hidden">
          {(cloudWords || said) && (
            <p role="status" className="mt-2 px-3 py-1 text-sm text-muted-foreground">
              {cloudWords ?? said}
            </p>
          )}
          </div>
          <div data-step className="rounded-lg empty:hidden">
          <Suspense>{refused instanceof NotSeen && !cannot && <Waits start={refused} />}</Suspense>
          <Suspense>{stopped && !(stopped instanceof NotSeen) && (
            <Refused error={stopped} words={startWords(stopped, project?.server ?? 'cloud')} chosen={chosen} onChoose={choose} onReset={() => (setRefused(undefined), setChosen({}))} onRetry={() => (setRefused(undefined), void start.refetch())} onAddRepo={picked ? () => navigate('project', { project: picked.id }) : undefined} onNoProject={() => (pick(NONE), focusComposer())} onHere={here || undefined} />
          )}</Suspense>
          </div>
          </div>
          {!inCloud && (without ? <Suspense><OwnPlanHint agent={start.data?.start.agent.value} /></Suspense> : <PlanHint />)}
          <Pills className="mt-4">
            <LocalBanner />
            <MissesInstalled />
          </Pills>
          <Slot name="home.below" />
          {!secret.on && <><Recents /><Starters inProject={!none} /></>}
        </div>
        </IncognitoPage>
      </div>
      {!phone && <BackgroundButton />}
    </>
  )
}
