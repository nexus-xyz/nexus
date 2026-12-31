import { OWN } from '@/models/ownAgents'
import { Suspense, type ReactNode, useEffect, useState } from 'react'
import { Cloud, Download, Folder, FolderMinus, FolderPlus, FolderX, GitBranch, GitPullRequest, Laptop, LayoutList, Settings } from 'lucide-react'
import type { Place, Project } from '@shared/nexus-kit/protocol/types'
import type { LinkedRepo } from '@shared/rest/projects'
import { Chip } from '@/features/composer'
import { ModelPicker } from '@/features/model-picker'
import { useCloudNotYet } from '@/features/safety'
import { pickProject } from '@/features/sidebar'
import { NOT_ALLOWED, useNotAllowed } from '@/models/connection'
import { namesAccounts, startOn } from '@/models/agents'
import { writeDraft, readDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { keepPayer } from '@/models/payer'
import { idle, part } from '@/models/registry'
import { useFreeRepos } from '@/models/repositories'
import { useArrangement } from '@/models/sessions/arrangement'
import type { CoreServerName } from '@/services/core'
import { platform } from '@/services/platform'
import { AgentMark, Button, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger, ProjectIcon, Skeleton } from '@/ui'

import { reviewNumber } from './reviewLink'
import { SearchMenu } from './SearchMenu'
import type { Intent } from './start'
import type { Pay, Start } from './startWith'

const ReviewDialog = part(() => import('./Review').then((m) => m.ReviewDialog))

interface Props {
  start: Start | undefined
  onChoose(change: Intent): void
}

const Picker = ({ chip, wide, children }: { chip: ReactNode; wide?: boolean; children: ReactNode }) => (
  <Menu>
    <MenuTrigger asChild>{chip}</MenuTrigger>
    <MenuContent className={wide ? 'w-80' : undefined}>{children}</MenuContent>
  </Menu>
)

const inCloud = (project: object) => 'server' in project && project.server === 'cloud'

/** So many repositories show before a search or "Show all". */
const FIRST = 8

/** `goes`: repositories on GitHub are listed too, and where one that is picked goes. `repo`: the one that is, and has no
 *  project yet. `unnamed`: nobody knows yet which project it is. */
export function ProjectChip({ project, unnamed, projects, onPick, onRepo, goes, repo: on, must }: { /** A session with no project makes no sense there. */ must?: boolean; project: Pick<Project, 'id' | 'name'> | undefined; unnamed?: boolean; projects: readonly Project[]; onPick(id: string): void; onRepo?(repo: LinkedRepo): void; goes?: 'here' | 'cloud'; repo?: LinkedRepo }) {
  const names = projects.map(({ name }) => name)
  // Projects of both kinds in one list: then the ones in the cloud say so.
  const mixed = projects.some(inCloud) && !projects.every(inCloud)
  const [opened, setOpened] = useState(false)
  const [all, setAll] = useState(false)
  // Read before anybody asks: a list that gets longer under the pointer jumps.
  useEffect(() => void (goes && idle().then(() => setOpened(true))), [goes])
  const linked = useFreeRepos(opened && !!goes, projects, goes)
  const repos = goes ? linked.repos : []
  const group = goes === 'here' ? 'On GitHub, cloned to this computer' : 'On GitHub, runs in the cloud'
  const clone = (source?: string) => openOverlay('clone-project', { source, onFolder: () => void pickProject().then((id) => id && onPick(id)), onDone: onPick })
  const hides = !all && repos.length > FIRST
  if (unnamed) return <Skeleton width={96} className="mx-2" />
  return (
    <SearchMenu
      chip={<Chip icon={on || project ? ProjectIcon : Folder} className="max-[359px]:[&>svg]:hidden" onPointerEnter={() => setOpened(true)}>{on?.name ?? project?.name ?? (must ? 'Choose a project' : 'No project')}</Chip>}
      onOpen={() => (setOpened(true), setAll(false), opened && goes && void linked.refetch())}
      label={goes ? 'Search projects and repositories' : 'Search projects'}
      empty="No projects yet"
      none={(search) => (goes && linked.linked !== undefined ? `No project or repository matches “${search}”` : `No project matches “${search}”`)}
      waits={!!goes && linked.isPending}
      note={
        !goes ? undefined : linked.isError ? (
          <>
            <span role="alert" className="min-w-0 flex-1">Couldn&apos;t load your repositories on GitHub.</span>
            <Button size="sm" onClick={() => void linked.refetch()}>
              Try again
            </Button>
          </>
        ) : linked.isPending ? (
          <span role="status">Loading your repositories on GitHub…</span>
        ) : undefined
      }
      rows={[
        ...(must ? [] : [{ key: 'none', name: 'No project', icon: FolderX, checked: !project && !on, run: () => onPick('none') }]),
        // Two projects can have one name: then the server that has each says which is which.
        ...projects.map((one) => ({ key: one.id, name: one.name, icon: ProjectIcon, hint: inCloud(one) ? (mixed ? 'Cloud' : undefined) : names.indexOf(one.name) !== names.lastIndexOf(one.name) ? LOCAL : undefined, checked: one.id === project?.id, run: () => onPick(one.id) })),
        ...repos.map((repo, at) => ({ key: repo.key, name: repo.name, mark: <AgentMark of="github" size={15} />, group, hidden: hides && at >= FIRST && repo.key !== on?.key, checked: repo.key === on?.key, run: () => (goes === 'here' ? clone(repo.name) : onRepo?.(repo)) })),
        ...(hides ? [{ key: 'all', name: `Show all ${repos.length} repositories`, more: true, group, run: () => setAll(true) }] : []),
        ...(goes && linked.linked === 0 ? [{ key: 'github', name: 'Connect GitHub…', mark: <AgentMark of="github" size={15} />, always: true, run: () => navigate('settings', { section: 'repositories' }) }] : []),
        ...(platform().has.folderPicker ? [{ key: '+', name: 'Open a folder…', icon: FolderPlus, always: true, run: () => void pickProject().then((id) => id && onPick(id)) }, { key: 'clone', name: 'Clone a repository…', icon: Download, always: true, run: () => clone() }] : []),
        ...(project && platform().has.localEngine ? [{ key: '*', name: 'Project settings…', icon: Settings, always: true, run: () => navigate('settings', { section: 'projects' }) }] : []),
      ]}
    />
  )
}

/** Where this app runs, in one word. The menu says the rest. */
export const LOCAL = 'Local'

const same = (a: Place, b: Place) => a.kind === b.kind && (a.machine ?? null) === (b.machine ?? null)

/** A server calls the computer it runs on "This computer". */
const nameOf = (one: { value: Place; name: string } | undefined) => (!one || (one.value.kind === 'local' && one.name === 'This computer') ? LOCAL : one.name)

/** This computer, where the administrator allows no sessions. */
export const NotHere = () => (
  <MenuCheckItem disabled checked={false} mark={<Icon icon={Laptop} />} detail={NOT_ALLOWED} onSelect={() => {}}>
    {LOCAL}
  </MenuCheckItem>
)
/** Under a place that somebody without an account sees and cannot have yet. */
export const NEEDS_ACCOUNT = 'Needs a Nexus account'
const PLACES: Record<string, string> = {
  local: 'On this computer. Stops when it sleeps',
  cloud: 'Runs on its own machine, even when you close your laptop',
}
/**
 * Where the session works, in one button: this computer or the cloud, and there in the project's folder or in a copy of
 * its own. One word says it: Local, Worktree or Cloud. `onCloud`: there is no account, or the cloud does not take this
 * organization yet, so the cloud is there to pick and says why.
 */
export function PlaceChip({ start, onChoose, onCloud, review, joined }: Props & { joined?: string; onCloud?(): void; review?: string }) {
  const [asking, setAsking] = useState(false)
  const notYet = useCloudNotYet()
  const notAllowed = useNotAllowed()
  if (!start) return <Skeleton width={96} className="mx-2" />
  const { where, worktree, base } = start.start
  const { where: all, worktree: copies, base: bases } = start.choices
  const places = notYet ? all.filter(({ value }) => value.kind !== 'cloud') : all
  const local = joined ? joined === 'local' : where.value.kind === 'local'
  const shown = joined ? [{ value: { kind: 'local' }, name: LOCAL }, { value: { kind: 'cloud' }, name: 'Cloud' }] as typeof places : places
  // A cloud session has a machine of its own: there is nothing to keep apart from.
  const own = where.value.kind === 'cloud' && !where.value.machine
  const apart = !own && copies.length > 0 && !!worktree.value
  const name = joined ? local ? LOCAL : 'Cloud' : nameOf(places.find(({ value }) => same(value, where.value)))
  return (
    <>
      <Picker wide chip={<Chip data-place spare={!review} icon={review ? GitPullRequest : local ? Laptop : Cloud}>{review ? `Review ${reviewNumber(review)}` : apart && local ? (name === LOCAL ? 'Worktree' : `${name}, worktree`) : name}</Chip>}>
        {shown.map(({ value, name }) => (
          <MenuCheckItem key={`${value.kind}:${value.machine ?? ''}`} checked={joined ? joined === value.kind : same(value, where.value)} mark={<Icon icon={value.kind === 'local' ? Laptop : Cloud} />} detail={value.kind === 'cloud' && value.machine ? 'Same machine, in a separate worktree' : PLACES[value.kind]} onSelect={() => onChoose({ where: value })}>
            {nameOf({ value, name })}
          </MenuCheckItem>
        ))}
        {onCloud && !places.some(({ value }) => value.kind === 'cloud') && (
          <MenuCheckItem checked={false} mark={<Icon icon={Cloud} />} detail={notYet ?? NEEDS_ACCOUNT} onSelect={onCloud}>
            Cloud
          </MenuCheckItem>
        )}
        {notAllowed && <NotHere />}
        {/* A server that makes no copies starts no reviews either. */}
        {!own && copies.includes(true) && (
          <>
            <MenuSeparator />
            {copies.map((on) => (
              <MenuCheckItem key={String(on)} checked={!review && on === worktree.value} mark={<Icon icon={on ? GitBranch : Folder} />} detail={on ? 'A separate copy on its own branch. Your files stay as they are' : 'Changes the files in the project’s own folder'} onSelect={() => onChoose({ worktree: on, base: undefined, review: undefined })}>
                {on ? 'New worktree' : 'Project folder'}
              </MenuCheckItem>
            ))}
            <MenuSeparator />
            <MenuItem movesFocus icon={GitPullRequest} detail="Checked out in your review folder" onSelect={() => setAsking(true)}>
              Review a pull request…
            </MenuItem>
          </>
        )}
      </Picker>
      {asking && (
        <Suspense><ReviewDialog
          onClose={() => setAsking(false)}
          onPick={(url) => {
            onChoose({ review: url, worktree: true, base: undefined })
            if (!readDraft('home').trim()) writeDraft('home', 'Review this pull request')
          }}
        /></Suspense>
      )}
      {!review && apart && bases.length > 0 && (
        <SearchMenu
          chip={<Chip icon={GitBranch} aria-label={base.value ? `From ${base.value}` : undefined}>{base.value ?? 'Pick a branch'}</Chip>}
          label="Search branches to start from"
          empty="No branches"
          none={() => 'No branch matches.'}
          rows={bases.map(({ value, name }) => ({ key: value, name, checked: value === base.value, run: () => onChoose({ base: value }) }))}
        />
      )}
    </>
  )
}

/** `pay`: who pays in the cloud, where a plan can. */
/** The agents are not known yet. A look that takes long says so. */
export function LooksUp() {
  const [long, setLong] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setLong(true), 1500)
    return () => clearTimeout(timer)
  }, [])
  return long ? <span role="status" className="truncate px-2 text-sm text-muted-foreground">Looking up your agents…</span> : <Skeleton width={120} className="mx-2" />
}

export function AgentChip({ start, onChoose, project, pay, named, own }: Props & { own?: Intent['own']; project: { id: string; server: CoreServerName }; pay?: Pay; /** The account of this computer that was picked for this start. */ named?: string }) {
  if (!start) return <LooksUp />
  const { agent, model, effort, mode, provider, where } = start.start
  const mine = own && { agent: OWN, model: own.id, effort: null, mode: null, choices: { agent: start.choices.agent, model: [{ value: own.id, name: own.name }], effort: [], mode: [] } }
  return (
    <ModelPicker
      at={{ server: project.server, project: project.id, where: where.value }}
      provider={providerOn(agent.value, pay) ?? provider.value}
      account={pay?.kind === 'plan' ? pay.login : named}
      agent={agent.value}
      model={model.value}
      effort={effort.value}
      mode={mode.value}
      choices={start.choices}
      {...mine}
      onPick={({ effort, account, payer, name, ...picked }) => {
        if (picked.agent === OWN) return onChoose({ own: { id: picked.model!, name: name! } })
        const change: Intent = picked
        if (change.agent || payer) {
          const runs = change.agent ?? agent.value
          // An account of the cloud is of this start only: it changes nothing on this computer.
          if (pay) change.plan = payer === 'subscription' ? account : null
          // It goes with this start, and new sessions start where they did. An older engine cannot take it so.
          else if (namesAccounts()) change.account = payer === 'subscription' && account !== undefined && runs ? { agent: runs, id: account } : undefined
          else if (account !== undefined && runs) startOn(runs, account)
          if (payer && runs) void keepPayer(runs, payer)
          // Another agent has other modes, and another model other efforts.
          return onChoose({ effort: undefined, ...(change.agent && { mode: undefined }), ...change })
        }
        if (change.model) return onChoose({ effort: undefined, model: change.model })
        onChoose(effort === undefined ? { mode: change.mode } : { effort: effort || undefined })
      }}
    />
  )
}

/** As a start names it. Undefined: the server says. */
export const providerOn = (agent: string | null | undefined, pay: Pay | undefined) => (!pay || pay.kind === 'reading' || pay.kind === 'unknown' ? undefined : pay.kind === 'nexus' ? 'nexus' : `subscription:${agent}:own`)

/** The sidebar section a new session is filed in. */
export function SectionChip({ section, onPick }: { section: string | undefined; onPick(section: string | undefined): void }) {
  const sections = useArrangement((s) => s.sections)
  if (sections.length === 0) return null
  return (
    <Picker chip={section ? <Chip icon={LayoutList}>{sections.find(({ id }) => id === section)?.name}</Chip> : <IconButton icon={LayoutList} label="Put it in a section" className="rounded-control!" />}>
      <MenuCheckItem checked={!section} mark={<Icon icon={FolderMinus} />} onSelect={() => onPick(undefined)}>
        No section
      </MenuCheckItem>
      <MenuSeparator />
      {sections.map(({ id, name }) => (
        <MenuCheckItem key={id} checked={id === section} mark={<Icon icon={LayoutList} />} onSelect={() => onPick(id)}>
          {name}
        </MenuCheckItem>
      ))}
    </Picker>
  )
}
