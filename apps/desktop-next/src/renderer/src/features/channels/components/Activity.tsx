import { Check, CheckCheck, FilePenLine, Inbox, MessagesSquare } from 'lucide-react'
import type { BoardDirectory, BoardInfo, BoardMessage } from '@shared/rest/board'
import { navigate, useRoute } from '@/models/navigation'
import { useTitle } from '@/lib/useTitle'
import { Button, EmptyState, Icon, IconButton, ListRow, ViewBar } from '@/ui'
import { useRecent, type Inbox as View } from '../activity'
import { byPriority } from '../unread'
import { clearUnread, useMarks } from '../board'
import { useDrafts } from '../send'
import { useFiles } from '../files'
import { readable, roomName } from '../text'
import { when } from './Message'

const views = {
  unread: { title: 'Unread', icon: Inbox, empty: 'You’re all caught up', hint: 'New mentions and direct messages appear here first.' },
  threads: { title: 'Threads', icon: MessagesSquare, empty: 'No recent threads', hint: 'Threads you open and new replies will appear here.' },
  drafts: { title: 'Drafts', icon: FilePenLine, empty: 'No drafts', hint: 'Start writing a message or reply to save it here.' },
}

interface Entry {
  channel: string
  root?: string
  last?: BoardMessage
  draft?: string
  label?: string
}

const visible = (directory: BoardDirectory, path: string) => directory.channels.includes(path) || directory.rooms?.some((room) => room.path === path)

function useSaved() {
  const drafts = useDrafts()
  const files = useFiles()
  const keys = new Set([...Object.keys(drafts), ...Object.keys(files)])
  const entries: Entry[] = []
  for (const key of keys) {
    const [channel, root] = key.split('\n')
    const draft = drafts[key]?.trim() || files[key]?.[0]?.name
    if (channel && draft) entries.push({ channel, root: root || undefined, draft })
  }
  return entries
}

export function ActivityLinks({ directory }: { directory: BoardDirectory }) {
  const route = useRoute()
  const drafts = useSaved().filter((entry) => visible(directory, entry.channel))
  const paths = useMarks((marks) => marks.paths)
  const unread = paths.filter((path) => visible(directory, path))
  return (
    <div aria-label="Channel activity" role="group" className="mb-2 border-b border-border pb-2">
      {(['unread', 'threads', 'drafts'] as const).map((view) => {
        const { title, icon } = views[view]
        const count = view === 'unread' ? unread.length : view === 'drafts' ? drafts.length : 0
        return <ListRow key={view} icon={icon} label={title} aria-label={title}
          selected={route.name === 'channels' && route.params.view === view}
          trailing={count > 0 && <span className="rounded-sm bg-selected px-1.5 text-xs font-medium tabular-nums">{count}</span>}
          onClick={() => navigate('channels', { view })} />
      })}
    </div>
  )
}

export function Activity({ view, directory, info }: { view: View; directory: BoardDirectory; info: BoardInfo }) {
  const { icon, title, empty, hint } = views[view]
  useTitle(title)
  const marks = useMarks()
  const recent = useRecent((state) => state.entries)
  const drafts = useSaved()
  const unread = byPriority(marks).map((channel): Entry => {
    const { last } = recent.find((entry) => entry.channel === channel) ?? {}
    return { channel, last, root: last?.re ?? undefined, label: marks.mentions?.includes(channel) ? 'Mention' : undefined }
  })
  const entries: Entry[] = (view === 'unread' ? unread : view === 'drafts' ? drafts : recent.filter((entry) => entry.thread))
    .filter((entry) => visible(directory, entry.channel))
  const person = (actor: string) => info.people.find((p) => p.actor === actor)
  return (
    <>
      <ViewBar border>
        <Icon icon={icon} className="text-icon" />
        <h1 className="min-w-0 flex-1 truncate text-base font-semibold">{title}</h1>
        {view === 'unread' && entries.length > 0 && <Button className="no-drag" variant="ghost" size="sm" icon={CheckCheck} onClick={() => clearUnread()}>Mark all as read</Button>}
      </ViewBar>
      {!entries.length ? <EmptyState className="flex-1" page icon={icon} title={empty} description={hint} /> : (
        <div className="scroll-y min-h-0 flex-1">
          <ul aria-label={title} className="mx-auto max-w-lane divide-y divide-border px-4 py-2">
            {entries.map(({ channel, root, draft, last, label }) => {
              const room = directory.rooms?.find((room) => room.path === channel)
              const name = room ? roomName(room, info.me, info.people) : `#${channel}`
              const by = last && (last.author?.name || person(last.actor)?.name)
              const body = draft || (last ? readable(last.text, (actor) => person(actor)?.handle) || last.attachments[0]?.name : undefined)
              return (
                <li key={`${channel}\n${root ?? ''}`} className="flex items-center gap-2 py-1">
                  <button type="button" className="transition-state min-w-0 flex-1 rounded-control px-3 py-2.5 text-left hover:bg-hover"
                    onClick={() => navigate('channel', { channel, thread: root, message: last?.id })}>
                    <div className="flex items-baseline gap-2">
                      <span className="truncate text-base font-medium">{name}</span>
                      {root && <span className="text-xs text-faint">Thread</span>}
                      {label && <span className="rounded-sm bg-selected px-1.5 text-xs">{label}</span>}
                      {last && <time className="ml-auto shrink-0 text-xs text-faint">{when(last.createdAt)}</time>}
                    </div>
                    {body && <p className="mt-1 line-clamp-2 text-sm break-words text-muted-foreground">{by && <span className="font-medium text-secondary">{by} · </span>}{body}</p>}
                  </button>
                  {view === 'unread' && <IconButton icon={Check} label={`Mark ${name} as read`} onClick={() => clearUnread(channel)} />}
                </li>
              )
            })}
          </ul>
        </div>
      )}
    </>
  )
}
