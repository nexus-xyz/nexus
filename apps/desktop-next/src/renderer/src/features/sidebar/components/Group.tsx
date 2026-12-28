import { memo, type ReactNode, useEffect, useRef, useState } from 'react'
import { CalendarClock, LayoutList, MoreHorizontal, Pin, Plus } from 'lucide-react'
import { useQuery } from '@tanstack/react-query'
import { groupKey, movedAll, type SidebarGroup } from '@shared/view-models'
import { EntryContextMenu, EntryItems } from '@/features/menus'
import { navigate } from '@/models/navigation'
import { fileSessions, orderGroups, renameSection, toggleGroup, toggleShowAll, useArrangement, useJustAdded, useLists, useSidebar, viewOf } from '@/models/sessions'
import { askStart } from '@/models/sessions/place'
import { useSchedules } from '@/models/schedules'
import { cn } from '@/lib/cn'
import { Checkbox, Chevron, Collapse, Icon, IconButton, type IconType, Input, Menu, MenuContent, MenuItem, MenuTrigger, ProjectIcon, StatusMark } from '@/ui'
import { dropTarget, endDrag, startDrag, useDrag, useDropMark } from '../drag'
import { toggle, useSelect } from '../select'
import { renameProject } from '../projects'
import { useRenamingProject, useRenamingSection } from '../sections'
import { DropMark } from './DropMark'
import { Away, FEW, idsOf, Rows, useNear } from './Rows'
import { SessionRow } from './SessionRow'

/** Where a new session in a project would run. A shared project can start in a folder of this computer or in the cloud, so its "+" says which. */
function usePlace(project: string | undefined) {
  const server = useLists((s) => s.projects.find(({ id }) => id === project)?.server)
  const start = useQuery({
    queryKey: ['start-place', server, project],
    enabled: !!project && server === 'cloud',
    staleTime: Infinity,
    queryFn: async () => {
      const { start } = await askStart('cloud', { project: project!, text: '' })
      return { here: start.where.value.kind === 'local' }
    },
  }).data
  return start ? (start.here ? ', on this computer' : ', in the cloud') : ''
}

interface Props {
  group: SidebarGroup
  letters: Record<string, string>
}

/**
 * A project or a section in its place in the list. In a long list one that is far from what the person sees is an empty box
 * of its height: it draws nothing and asks its server nothing. `long`: the list is. `first`: it is in the first picture.
 */
export const Group = memo(function Group({ long, first, ...props }: Props & { long: boolean; first: boolean }) {
  const { kind, id, name, folded, rows, hidden, key } = props.group
  const box = useRef<HTMLElement>(null)
  const near = useNear(box, first, rows) || !long
  // A project the person just added can be out of sight in a long list. (A new section's name field scrolls by itself.)
  const added = useJustAdded((s) => kind === 'project' && s.project === id)
  useEffect(() => {
    if (!added) return
    useJustAdded.setState({ project: undefined })
    // Behind the rows that make room for it.
    setTimeout(() => box.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }), 250)
  }, [added])
  // A new section asks for its name at once, wherever it is.
  const naming = useRenamingSection((s) => kind === 'section' && s.section === id)
  // The browser ends a drag whose head leaves the page.
  const dragged = useDrag((s) => s.id === key)
  const all = useArrangement((s) => s.showAll.includes(key))
  if (near || naming || dragged)
    return (
      <section ref={box} aria-label={name} className="mt-2">
        <Whole {...props} />
      </section>
    )
  // The head, then each row, one line for a list with none, and "Show more".
  const lines = folded ? 0 : (rows.length || 1) + Number(hidden > 0 || all)
  return (
    <section ref={box} aria-label={name} className="relative mt-2" style={{ height: `calc(var(--spacing-row) + ${lines} * var(--spacing-line))` }} data-away={folded || rows.length === 0 ? undefined : idsOf(rows)}>
      {!folded && <Away rows={rows} top="var(--spacing-row)" />}
    </section>
  )
})

/** It folds, and is dragged by its head into the person's one order. */
function Whole({ group, letters }: Props) {
  const { key, kind, id, name, pinned, folded, mark, rows, hidden } = group
  const all = useArrangement((s) => s.showAll.includes(key))
  const searching = useSidebar((s) => s.query.trim() !== '')
  const selecting = useSelect((s) => s.on)
  const picked = useSelect((s) => rows.filter((row) => s.ids.has(row.id)).length)
  const renamingSection = useRenamingSection((s) => kind === 'section' && s.section === id)
  const renamingProject = useRenamingProject((s) => kind === 'project' && s.project === id)
  const renaming = renamingSection || renamingProject
  // Its computer's or the cloud's list did not come, which the line on top says. So nobody knows whether it is empty.
  const unread = useLists((s) => {
    const server = kind === 'project' && s.projects.find((one) => one.id === id)?.server
    return !!server && !!s.failed[server]
  })
  const { aliases } = useLists((s) => s.joined)
  const projects = useLists((s) => s.projects)
  const folders = aliases.size ? projects.filter((folder) => aliases.get(folder.id) === id) : []
  const place = usePlace(kind === 'project' ? id : undefined)
  const drop = useDropMark(key)
  const lifted = useDrag((s) => s.id === key)
  const planned = useSchedules((s) => kind === 'project' && s.list.some((one) => one.project === id))
  const waits = useSchedules((s) => (kind === 'project' ? s.list.find((one) => one.project === id && one.waitsForPerson && !one.enabled)?.id : undefined))
  const icon = kind === 'section' ? LayoutList : ProjectIcon

  const move = dropTarget(
    key,
    (drag, after) => {
      if (drag.kind === 'group') return drag.id !== key ? (after ? 'after' : 'before') : undefined
      // A session is filed in a section, or goes back to its own project.
      if (drag.kind !== 'session' || drag.from === key) return
      const { sessions, joined } = useLists.getState()
      const project = sessions.get(drag.id!)?.row.project
      return kind === 'section' || (project && (joined.aliases.get(project) ?? project) === id) ? 'into' : undefined
    },
    (drag, after) => {
      if (drag.kind === 'group') {
        const listed = useSidebar.getState().rail.work.groups.map(groupKey)
        const order = movedAll(listed, [drag.id!], key, after)
        return order && orderGroups(order)
      }
      const { ids } = useSelect.getState()
      fileSessions(ids.has(drag.id!) ? [...ids] : [drag.id!], kind === 'section' ? id : undefined)
    },
  )

  const head = (
    <div className={cn('group/head transition-state relative flex h-row items-center rounded-control hover:bg-hover', lifted && 'opacity-40')} draggable={!searching && !renaming} onDragStart={(e) => startDrag(e, { kind: 'group', id: key })} onDragEnd={endDrag} {...move}>
      {selecting && rows.length > 0 && <Checkbox checked={picked === rows.length ? true : picked > 0 ? 'indeterminate' : false} onCheckedChange={() => toggle(...rows.map((row) => row.id))} label={`Select all in ${name}`} className="ml-2" />}
      {renaming ? (
        <RenameHead
          icon={icon}
          label={kind === 'section' ? 'Section name' : 'Project name'}
          name={name}
          done={(next) => {
            if (kind === 'section') {
              useRenamingSection.setState({ section: undefined })
              if (next) renameSection(id, next)
            } else {
              useRenamingProject.setState({ project: undefined })
              if (next && next !== name) void renameProject(id, next)
            }
          }}
        />
      ) : (
        <button type="button" aria-expanded={!folded} onClick={() => toggleGroup(key)} className="flex h-full min-w-0 flex-1 items-center gap-2 rounded-control px-2 text-left text-row font-medium text-foreground active:bg-pressed">
          {!selecting && <Icon icon={icon} size={18} className="-mx-px text-icon" />}
          <span className="fade-end min-w-0 flex-1">{name}</span>
          {/* Its buttons take the place of its marks while the pointer or the focus is on it. */}
          <span className={cn('flex shrink-0 items-center justify-end gap-1.5', !selecting && 'group-focus-within/head:invisible group-hover/head:invisible group-has-data-[state=open]/head:invisible', !selecting && (kind === 'project' ? 'group-focus-within/head:min-w-11 group-hover/head:min-w-11 group-has-data-[state=open]/head:min-w-11' : 'group-focus-within/head:min-w-5 group-hover/head:min-w-5'))}>
            {planned && (
              <>
                <Icon icon={CalendarClock} size={12} className={waits ? 'text-waiting' : 'text-faint'} />
                <span className="sr-only">Has schedules</span>
              </>
            )}
            {pinned && <Icon icon={Pin} size={12} className="text-faint" />}
            {mark && <StatusMark mark={mark} />}
          </span>
          <Chevron open={!folded} className="-mr-0.5 -ml-1 text-faint" />
        </button>
      )}
      {!selecting && !renaming && (
        <span className="transition-state absolute right-[25px] flex opacity-0 group-focus-within/head:opacity-100 group-hover/head:opacity-100 has-data-[state=open]:opacity-100">
          <Menu>
            <MenuTrigger asChild>
              <IconButton icon={MoreHorizontal} label={`More for ${name}`} size="sm" tooltip={false} />
            </MenuTrigger>
            <MenuContent>{kind === 'project' ? <EntryItems menu="project" about={{ project: id }} /> : <EntryItems menu="section" about={{ section: id }} />}</MenuContent>
          </Menu>
          {kind === 'project' && (folders.length ? (
            <Menu>
              <MenuTrigger asChild><IconButton icon={Plus} label="New session" aria-label={`New session in ${name}`} size="sm" /></MenuTrigger>
              <MenuContent>
                <MenuItem onSelect={() => navigate('home', { project: id })}>Cloud</MenuItem>
                {folders.map((folder) => <MenuItem key={folder.id} onSelect={() => navigate('home', { project: folder.id })}>On this computer · {folder.name}</MenuItem>)}
              </MenuContent>
            </Menu>
          ) : <IconButton icon={Plus} label={`New session${place}`} aria-label={`New session in ${name}${place}`} side="right" size="sm" onClick={() => navigate('home', { project: id })} />)}
        </span>
      )}
      <DropMark where={drop} />
    </div>
  )
  const menu = (children: ReactNode) =>
    kind === 'project' ? (
      <EntryContextMenu menu="project" about={{ project: id }}>
        <div>{children}</div>
      </EntryContextMenu>
    ) : (
      <EntryContextMenu menu="section" about={{ section: id }}>
        <div>{children}</div>
      </EntryContextMenu>
    )
  return (
    <>
      {menu(head)}
      {/* The height of a long list would be laid out on each frame. */}
      <Collapse open={!folded} room={rows.length > FEW ? 'at-once' : 'moves'}>
          {waits && (
            <button type="button" onClick={() => navigate('settings', { section: 'schedules', row: waits })} className="transition-state flex h-line w-full items-center rounded-control pl-8 text-sm text-waiting hover:bg-hover">
              Schedule needs your approval
            </button>
          )}
          <Rows rows={rows} still={searching}>{(row) => <SessionRow key={viewOf(row.id)} row={row} indent letter={letters[row.id]} group={searching ? undefined : key} pick />}</Rows>
          {rows.length === 0 && !unread && <div className="flex h-line items-center pl-8 text-sm text-faint">{kind === 'section' ? 'Drag a session here' : 'No sessions yet'}</div>}
          {(hidden > 0 || all) && (
            <button type="button" onClick={() => toggleShowAll(key)} className="transition-state flex h-line w-full items-center rounded-control pl-8 text-sm text-faint hover:bg-hover hover:text-foreground">
              {hidden > 0 ? `Show ${hidden} more` : 'Show less'}
            </button>
          )}
      </Collapse>
    </>
  )
}

function RenameHead({ icon, label, name, done }: { icon: IconType; label: string; name: string; done(next?: string): void }) {
  const [text, setText] = useState(name)
  const end = (keep: boolean) => done((keep && text.trim()) || undefined)
  return (
    <span className="flex min-w-0 flex-1 items-center gap-0.5 pr-1 pl-2">
    <Icon icon={icon} size={18} className="-mx-px text-icon" />
    <Input
      autoFocus
      aria-label={label}
      value={text}
      onFocus={(e) => e.target.select()}
      onChange={(e) => setText(e.target.value)}
      onBlur={() => end(true)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') end(true)
        else if (e.key === 'Escape') end(false)
        else return
        e.preventDefault()
      }}
      className="h-6.5! px-1.5!"
    />
    </span>
  )
}
