import type { SidebarGroup } from '@shared/view-models'
import { memo, Suspense, useEffect, useRef, useState } from 'react'
import { AlarmClock, BellDot, CircleCheck, Download, FolderOpen, FolderPlus, LayoutList, Plus, SquarePen, X } from 'lucide-react'
import { BotsGroup, Held, keepRows, NexusFound, useHeldRows, WaitingBots } from '@/features/bots'
import { useBotsWaiting } from '@/models/botAttention'
import { CloudNotYet } from '@/features/safety'
import { Following } from '@/features/team'
import { useAccess } from '@/models/access'
import { commands, part } from '@/models/registry'
import { findSessions, holdSidebar, isListed, retryLists, useHasSaved, useLists, useSidebar, viewOf } from '@/models/sessions'
import { useNexusThere } from '@/models/nexusState'
import { platform } from '@/services/platform'
import { AnimatedList, Button, Collapse, EmptyState, IconButton, ListRow, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, SearchField, Swap } from '@/ui'
import { pickProject } from '../pickProject'
import { openOverlay } from '@/models/overlay'
import { useFold } from '../rows'
import { newSection } from '../sections'
import { useSelect } from '../select'
import { useFind } from '../find'
import { Archived, Aside } from './Aside'
import { EdgeCue } from './EdgeCue'
import { Group } from './Group'
import { Loading } from './Loading'
import { NexusChats } from './NexusChats'
import { RailList } from './RailList'
const SavedList = part(() => import('./SavedList').then((m) => m.SavedList))
import { SessionRow } from './SessionRow'

const BulkBar = part(() => import('./BulkBar').then((m) => m.BulkBar))

/** The Work tab: sections and projects in the person's order, the sessions put aside, and Archived held at the foot. */
export function Work() {
  const finding = useFind((s) => s.open)
  const selecting = useSelect((s) => s.on)
  return (
    <RailList
      title="Work"
      actions={<NewMenu />}
      head={
        <>
          {finding && <Find />}
          {selecting && (
            <Suspense>
              <BulkBar />
            </Suspense>
          )}
        </>
      }
      foot={<Foot />}
    >
      <List />
    </RailList>
  )
}

function Foot() {
  return <Archived rows={useSidebar((s) => s.rail.work.archived)} pick />
}

function NewMenu() {
  const shared = commands.get('project.new')
  const bot = commands.get('bot.new')
  return (
    <Menu>
      <MenuTrigger asChild>
        <IconButton icon={Plus} label="New" className="size-6.5 bg-control shadow-raised hover:bg-control-hover" />
      </MenuTrigger>
      <MenuContent>
        <MenuItem icon={SquarePen} movesFocus onSelect={() => commands.get('session.new')?.run()}>
          New session
        </MenuItem>
        <MenuSeparator />
        {shared?.when?.() && (
          <MenuItem icon={shared.icon} movesFocus onSelect={shared.run}>
            {shared.label}
          </MenuItem>
        )}
        {platform().has.folderPicker && (
          <MenuItem icon={FolderPlus} onSelect={() => void pickProject()}>
            New project from a folder…
          </MenuItem>
        )}
        {platform().has.folderPicker && (
          <MenuItem icon={Download} movesFocus onSelect={() => openOverlay('clone-project', { onFolder: () => void pickProject() })}>
            Clone a repository…
          </MenuItem>
        )}
        <MenuItem icon={LayoutList} movesFocus onSelect={() => void newSection()}>
          New section
        </MenuItem>
        {bot?.when?.() && (
          <MenuItem icon={bot.icon} movesFocus onSelect={bot.run}>
            {bot.label}
          </MenuItem>
        )}
      </MenuContent>
    </Menu>
  )
}

function Find() {
  const query = useSidebar((s) => s.query)
  const input = useRef<HTMLInputElement>(null)
  const asked = useFind((s) => s.asked)
  useEffect(() => input.current?.focus(), [asked])
  const close = () => {
    findSessions('')
    useFind.setState({ open: false })
  }
  return (
      <SearchField
        ref={input}
        aria-label="Find a session"
        placeholder="Find a session"
        value={query}
        onChange={(e) => findSessions(e.target.value)}
        onKeyDown={(e) => {
          if (e.key !== 'Escape') return
          e.preventDefault()
          if (query) findSessions('')
          else close()
        }}
        className="mx-2 mb-1.5 shrink-0 animate-fade pr-1.25"
        trailing={<IconButton icon={X} label="Close find" size="sm" tooltip={false} onClick={close} />}
      />
  )
}

function List() {
  const { groups, apart, snoozed, settled } = useSidebar((s) => s.rail.work)
  const waits = useSidebar((s) => s.rail.waiting)
  const letters = useSidebar((s) => s.rail.letters)
  const loaded = useSidebar((s) => s.loaded)
  const searching = useSidebar((s) => s.query.trim() !== '')
  const failed = useLists((s) => s.failed)
  const again = <Button size="sm" onClick={retryLists}>Try again</Button>
  const saved = useHasSaved()
  // What was not here at the start comes in softly.
  const [waited] = useState(!loaded)
  const arrived = useLists((s) => [s.loaded, s.projectsIn].map((one) => [one.local, one.cloud, one.nexus].join()).join())
  const waiting = useLists((s) => !isListed(s, 'cloud') || (platform().has.localEngine && (!isListed(s, 'local') || s.unsure)))
  if (!loaded) {
    if (saved) return <Suspense><SavedList /></Suspense>
    return failed.cloud || failed.local ? <EmptyState title="Couldn't load your sessions" action={again} /> : <Loading />
  }
  if (searching && groups.length === 0 && !apart) {
    return <EmptyState title="No projects or sessions found" description="Try another name or branch." action={<Button size="sm" onClick={() => findSessions('')}>Clear search</Button>} />
  }
  const near = nearOf(groups)
  return (
    <div className={waited ? 'animate-fade' : undefined} onPointerEnter={() => holdSidebar(true)} onPointerLeave={() => holdSidebar(false)}>
      <EdgeCue side="top" />
      {(failed.cloud || failed.local) && (
        <p role="alert" className="flex items-center gap-2 px-2 py-1 text-sm text-secondary">
          <span className="min-w-0 flex-1">{failed.cloud ? "Couldn't load cloud sessions." : "Couldn't load the sessions on this computer."}</span>
          {again}
        </p>
      )}
      {/* Its children move for each other: a session that comes, goes or changes place moves what is below it. */}
      <AnimatedList still={searching} from={arrived} of={shapeOf([{ key: 'waits', rows: waits }, ...(apart ? [apart] : []), ...groups, { key: 'snoozed', rows: snoozed }, { key: 'done', rows: settled }])}>
      {!searching && <NeedsYou key="needs-you" />}
      {!searching && <Bots key="bots" />}
      {/* A search hides the bots, and finds the sessions with Nexus under its row all the same. */}
      {searching && apart && (
        <div key="nexus" className="mt-2">
          <Suspense>
            <NexusFound />
          </Suspense>
          <NexusChats />
        </div>
      )}
      {groups.length === 0 && !(waiting && saved) && (
        <div key="none" className="mt-2">
          {commands.get('project.new')?.when?.() && <ListRow icon={FolderPlus} label="New project" onClick={() => commands.get('project.new')?.run()} />}
          {platform().has.folderPicker && <ListRow icon={FolderOpen} label="Open a folder" onClick={() => void pickProject()} />}
        </div>
      )}
      {groups.map((group, at) => (
        <Group key={group.key} group={group} letters={letters} long={near < Infinity} first={at < (waited ? Math.min(near, ARRIVE) : near)} />
      ))}
      {!searching && <Following key="following" />}
      <Aside key="snoozed" id="snoozed" icon={AlarmClock} title="Snoozed" rows={snoozed} pick />
      <Aside key="done" id="done" icon={CircleCheck} title="Done" rows={settled} pick />
      </AnimatedList>
      {saved && !searching && <Suspense><SavedList /></Suspense>}
      {!searching && <CloudNotYet look="row" />}
      <EdgeCue side="bottom" />
    </div>
  )
}

/** How many of the first groups fill the window, however tall it is. All of them, where the list is not long. */
function nearOf(groups: readonly SidebarGroup[]): number {
  if (groups.reduce((sum, { rows }) => sum + 1 + rows.length, 0) <= LONG) return Infinity
  let room = window.innerHeight
  const past = groups.findIndex(({ folded, rows }) => (room -= LINE * (folded ? 1 : 2 + rows.length)) < 0)
  return past < 0 ? groups.length : past + 1
}
/** Of a long list that comes while the person looks, so many projects are drawn with it. The others follow in the next frames, from the top. */
const ARRIVE = 2
/** Heads and rows of all groups. Up to here all of them are in the page. */
const LONG = 100
/** The height of a line, in px (`--spacing-line`). Larger text makes it more, and then a few too many are drawn. */
const LINE = 32

/** Which sessions stand where, in one word. */
const shapeOf = (all: readonly { key: string; rows: readonly { id: string }[] }[]) => all.map(({ key, rows }) => [key, ...rows.map(({ id }) => id)].join(' ')).join('\n')

const CHATS = <NexusChats />

/**
 * The bots, where they are on. A change of the sessions does not draw them again. Their part loads once the sessions are
 * drawn, and the sessions do not wait for it. Until then its place is held, so the projects below do not move under the
 * pointer.
 */
const Bots = memo(function Bots() {
  const { signedIn, known: answered, roleName, features } = useAccess()
  const known = signedIn && answered
  const rows = useHeldRows()
  const bots = !!features.bots
  // Nexus is the first of them, also where the organization has turned bots off. Its row stays while sessions are listed
  // under it: they show nowhere else.
  const there = useNexusThere()
  const listed = useSidebar((s) => !!s.rail.work.apart)
  const nexus = there || listed
  const on = known ? bots || nexus : rows !== undefined
  // Gateway said that they are off. A failed read says nothing.
  const off = !!roleName && !on
  useEffect(() => void (off && keepRows(undefined)), [off])
  const folded = useFold('bots-folded')
  const all = useFold('bots-all')
  return (
    <div>
      {on && (
        <Suspense fallback={<Held folded={folded[0]} rows={rows} />}>
          {known ? <BotsGroup on={bots} nexus={nexus} chats={CHATS} folded={folded} all={all} /> : <Held folded={folded[0]} rows={rows} />}
        </Suspense>
      )}
    </div>
  )
})

/** The sessions and bots that wait on the person, wherever they are filed. */
const NeedsYou = memo(function NeedsYou() {
  const waiting = useSidebar((s) => s.rail.waiting)
  const bots = useBotsWaiting()
  const count = waiting.length + bots.length
  const [open, toggle] = useFold('needs-you')
  return (
    <div>
      <ListRow
        icon={BellDot}
        className="text-foreground!"
        label="Needs input"
        aria-expanded={open}
        aria-label={count > 0 ? `Needs input ${count}` : 'Needs input'}
        onClick={toggle}
        trailing={count > 0 && <Swap of={count} className="h-4.5 min-w-4.5 shrink-0 justify-center rounded-full bg-selected px-1.5 text-xs font-medium tabular-nums text-foreground">{count}</Swap>}
      />
      <Collapse open={open}>
        <AnimatedList>
          {count === 0 && <div key="none" className="flex h-line items-center pl-8 text-sm text-faint">Nothing needs your input</div>}
          {bots.length > 0 && (
            <div key="bots">
              <Suspense>
                <WaitingBots bots={bots} />
              </Suspense>
            </div>
          )}
          {waiting.map((row) => <SessionRow key={viewOf(row.id)} row={row} indent />)}
        </AnimatedList>
      </Collapse>
    </div>
  )
})
