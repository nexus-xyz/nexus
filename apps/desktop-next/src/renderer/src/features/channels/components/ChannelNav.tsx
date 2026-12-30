import { memo, useState, type DragEvent, type ReactNode } from 'react'
import { ArrowDown, ArrowUp, Bell, BellOff, ListFilter, FolderMinus, FolderPlus, Hash, MoreHorizontal, Pencil, Plus, RefreshCw, Users } from 'lucide-react'
import { serviceIcon } from '@/features/service-icon'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { cn } from '@/lib/cn'
import { Button, Chevron, Collapse, ContextMenu, ContextMenuItem, Icon, IconButton, Input, ListRow, Menu, MenuContent, MenuItem, MenuTrigger, Skeleton, StatusMark } from '@/ui'
import { ActivityLinks } from './Activity'
import { toggleMute, useMuted } from '../activity'
import { muteKey } from '../unread'
import { clearUnread, refresh, useBoard, useDirectory, useMarks, useOpenChannel } from '../board'
import { addGroup, fileChannel, foldGroup, moveGroup, nameProblem, removeGroup, renameGroup, useGroups } from '../groups'
import { roomName } from '../text'
import { useSlack } from '../slack'
import { scopedStore } from '@/models/scope'
import { PersonAvatar } from '@/features/faces'
import { userOf } from '../people'

const SLACK = serviceIcon('slack')

const DRAGGED = 'application/x-nexus-channel'

/** The group whose name is being typed. */
const useRenaming = scopedStore<{ at?: number }>(() => ({}))
const useFilter = scopedStore(() => ({ unreadOnly: false }))
const setRenaming = (at: number | undefined) => useRenaming.setState({ at })

/** What stands beside the tab's name: what can be done to the list of channels. */
export function ChannelActions() {
  return useBoard() ? <Actions /> : null
}

function Actions() {
  const slack = useSlack().data
  const { unreadOnly } = useFilter()
  return (
    <>
      <IconButton icon={ListFilter} label={unreadOnly ? 'Show all chats' : 'Show unread only'} aria-pressed={unreadOnly} active={unreadOnly} size="sm" onClick={() => useFilter.setState({ unreadOnly: !unreadOnly })} />
      {slack && <IconButton icon={SLACK} label={slack.linked ? 'Slack connected' : 'Connect Slack'} size="sm" onClick={() => openOverlay('slack')} />}
      <IconButton icon={Plus} label="New channel" size="sm" onClick={() => openOverlay('new-channel')} />
      <IconButton icon={FolderPlus} label="New channel group" size="sm" onClick={() => setRenaming(addGroup())} />
      <IconButton icon={RefreshCw} label="Refresh channels" size="sm" onClick={() => void refresh()} />
    </>
  )
}

/** The channels and direct messages of the Channels tab. Draws nothing without a board. */
export function ChannelNav() {
  const info = useBoard()
  return info ? <Nav /> : null
}

function Nav() {
  const info = useBoard()!
  const directory = useDirectory()
  const unread = useMarks((marks) => marks.paths)
  const mentions = useMarks((marks) => marks.mentions)
  const open = useOpenChannel()
  const [folded, setFolded] = useState<readonly string[]>([])
  const { data, isPending, isError } = directory
  const groups = useGroups()
  const renaming = useRenaming((s) => s.at)
  const { unreadOnly } = useFilter()
  const shown = (path: string) => !unreadOnly || unread.includes(path)
  const rooms = data?.rooms?.filter((room) => shown(room.path))

  const row = (path: string) => {
    const bold = unread.includes(path) && open !== path
    return { path, open: open === path, bold, dot: bold && (path.startsWith('dm/') || !!mentions?.includes(path)) }
  }
  const section = (title: string, actions: ReactNode, rows: ReactNode) => {
    const shut = folded.includes(title)
    return (
      <section aria-label={title} className="mt-2">
        <Head name={title} open={!shut} onClick={() => setFolded(shut ? folded.filter((one) => one !== title) : [...folded, title])}>
          {actions}
        </Head>
        <Collapse open={!shut}>{rows}</Collapse>
      </section>
    )
  }
  const channelRow = (path: string) => <ChannelRow key={path} {...row(path)} groups={groups} />
  const dropOn = (at: number) => ({
    onDragOver: (e: DragEvent) => e.dataTransfer.types.includes(DRAGGED) && e.preventDefault(),
    onDrop: (e: DragEvent) => fileChannel(e.dataTransfer.getData(DRAGGED), at),
  })
  const groupSection = (at: number) => {
    const group = groups[at]!
    const paths = group.paths.filter((path) => data?.channels.includes(path) && shown(path))
    if (unreadOnly && !paths.length && renaming !== at) return null
    return (
      <section key={group.name} aria-label={group.name} className="mt-2" {...dropOn(at)}>
        {renaming === at ? (
          <RenameGroup at={at} name={group.name} done={() => setRenaming(undefined)} />
        ) : (
          <Head name={group.name} open={!group.folded} onClick={() => foldGroup(at)}>
            <Menu>
              <MenuTrigger asChild>
                <IconButton icon={MoreHorizontal} label={`More for ${group.name}`} size="sm" tooltip={false} />
              </MenuTrigger>
              <MenuContent align="end">
                <MenuItem icon={Pencil} movesFocus onSelect={() => setRenaming(at)}>
                  Rename
                </MenuItem>
                <MenuItem icon={ArrowUp} disabled={at === 0} onSelect={() => moveGroup(at, -1)}>
                  Move up
                </MenuItem>
                <MenuItem icon={ArrowDown} disabled={at === groups.length - 1} onSelect={() => moveGroup(at, 1)}>
                  Move down
                </MenuItem>
                <MenuItem icon={FolderMinus} onSelect={() => removeGroup(at)}>
                  Ungroup
                </MenuItem>
              </MenuContent>
            </Menu>
          </Head>
        )}
        <Collapse open={!group.folded}>{paths.length ? paths.map(channelRow) : line('Drag a channel here')}</Collapse>
      </section>
    )
  }
  const loose = data?.channels.filter((path) => shown(path) && !groups.some((group) => group.paths.includes(path))) ?? []
  const line = (text: string) => <div className="flex h-line items-center pl-8 text-sm text-faint">{text}</div>

  // The tab is named "Channels", so the channels in no group stand under that name, before the groups.
  return (
    <>
      {data && <ActivityLinks directory={data} />}
      {unreadOnly && <Button size="sm" variant="ghost" icon={ListFilter} onClick={() => useFilter.setState({ unreadOnly: false })}>Show all chats</Button>}
      {isPending ? (
        <div aria-busy className="flex flex-col gap-3 py-2 pl-8">
          <Skeleton width="60%" />
          <Skeleton width="45%" />
        </div>
      ) : isError && !data ? (
        <div className="flex items-center gap-2 pr-1 pl-8 text-xs text-muted-foreground">
          <span className="min-w-0 flex-1">Couldn&apos;t load. {directory.error.message}</span>
          <Button size="sm" variant="ghost" onClick={() => void directory.refetch()}>
            Retry
          </Button>
        </div>
      ) : data!.channels.length === 0 ? (
        line('No channels yet.')
      ) : (
        loose.length > 0 && (
          <div role="group" aria-label="Channels">
            {loose.map(channelRow)}
          </div>
        )
      )}
      {groups.map((_, at) => groupSection(at))}
      {rooms &&
        section(
          'Direct messages',
          <IconButton icon={Plus} label="New direct message" size="sm" onClick={() => openOverlay('new-direct-message')} />,
          rooms.length === 0
            ? line(unreadOnly ? 'No unread messages.' : 'No direct messages yet.')
            : rooms.map((room) => {
                const name = roomName(room, info.me, info.people)
                return <Row key={room.path} {...row(room.path)} label={name} lead={room.members.length > 2 ? <Icon icon={Users} size={18} className="text-icon" /> : <PersonAvatar person={room.members.find((id) => id !== userOf(info.me))} name={name} size={20} className="-m-0.5 bg-selected!" />} />
              }),
        )}
    </>
  )
}

interface RowProps {
  path: string
  open: boolean
  bold: boolean
  /** Something for the person, not only something new. */
  dot: boolean
}

function Row({ path, open, bold, dot, label, lead }: RowProps & { label: string; lead: ReactNode }) {
  const muted = useMuted((all) => all[muteKey(path)])
  return (
    <ListRow
      lead={<span className="flex size-4 shrink-0 items-center justify-center">{lead}</span>}
      label={label}
      selected={open}
      aria-label={bold ? `${label}, unread` : label}
      className={cn(bold && 'font-semibold text-foreground!')}
      trailing={muted ? <Icon icon={BellOff} size={13} className="text-faint" /> : dot && <StatusMark mark="unread" />}
      onClick={() => navigate('channel', { channel: path })}
    />
  )
}

/** A group's name with its fold, as a project's in Work, and one step quieter: it has no icon. */
function Head({ name, open, onClick, children }: { name: string; open: boolean; onClick(): void; children?: ReactNode }) {
  return (
    <div className="flex h-row items-center gap-0.5 pr-1">
      <button type="button" aria-expanded={open} onClick={onClick} className="transition-state flex h-full min-w-0 flex-1 items-center gap-1 rounded-control px-2 text-left text-sm font-medium text-muted-foreground hover:bg-hover hover:text-foreground active:bg-pressed">
        <span className="min-w-0 truncate">{name}</span>
        <Chevron open={open} className="text-faint" />
      </button>
      {children}
    </div>
  )
}

/** Memoized: an organization can have hundreds, and one press changes two. */
const ChannelRow = memo(function ChannelRow({ groups, ...row }: RowProps & { groups: ReturnType<typeof useGroups> }) {
  const { path } = row
  const muted = useMuted((all) => all[muteKey(path)])
  const at = groups.findIndex((group) => group.paths.includes(path))
  return (
    <ContextMenu
      content={
        <>
          {row.bold && <ContextMenuItem onSelect={() => clearUnread(path)}>Mark as read</ContextMenuItem>}
          <ContextMenuItem icon={muted ? Bell : BellOff} onSelect={() => toggleMute(path)}>{muted ? 'Unmute channel' : 'Mute channel'}</ContextMenuItem>
          {groups.map((group, i) => i !== at && (
            <ContextMenuItem key={group.name} icon={FolderPlus} onSelect={() => fileChannel(path, i)}>
              Move to {group.name}
            </ContextMenuItem>
          ))}
          {at >= 0 ? (
            <ContextMenuItem icon={FolderMinus} onSelect={() => fileChannel(path, undefined)}>
              Remove from group
            </ContextMenuItem>
          ) : (
            <ContextMenuItem icon={Plus} onSelect={() => fileChannel(path, addGroup())}>
              Move to a new group
            </ContextMenuItem>
          )}
        </>
      }
    >
      <div draggable onDragStart={(e) => e.dataTransfer.setData(DRAGGED, path)}>
        <Row {...row} label={path} lead={<Icon icon={Hash} size={18} className="text-icon" />} />
      </div>
    </ContextMenu>
  )
})

function RenameGroup({ at, name, done }: { at: number; name: string; done(): void }) {
  const [text, setText] = useState(name)
  const problem = nameProblem(text, at)
  const end = (keep: boolean) => {
    if (keep && !problem) renameGroup(at, text)
    done()
  }
  return (
    <div className="px-0.5">
      <Input
        autoFocus
        aria-label="Group name"
        aria-invalid={!!problem}
        value={text}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => end(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') !problem && end(true)
          else if (e.key === 'Escape') end(false)
          else return
          e.preventDefault()
        }}
        className="h-7 text-sm"
      />
      {problem && (
        <p role="alert" className="px-1 text-xs text-destructive">
          {problem}
        </p>
      )}
    </div>
  )
}
