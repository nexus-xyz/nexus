import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { Bell, BellOff, Ellipsis, Hash, MessageSquare, Search, Sparkles, Users, X } from 'lucide-react'
import { serviceIcon } from '@/features/service-icon'
import { useQuery } from '@tanstack/react-query'
import type { BoardInfo, BoardRoom } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { keyCaps } from '@/models/keys'
import { navigate, replaceRoute, useNavigation } from '@/models/navigation'
import { call } from '@/services/platform'
import { useTitle } from '@/lib/useTitle'
import { Button, EmptyState, Icon, IconButton, Popover, PopoverContent, PopoverTrigger, Splitter, Tooltip, ViewBar } from '@/ui'
import { left, read, rootsOf, useBoard, useDirectory, useMarks, useThread, useThreads, useThreadSession, useThreadTarget } from '../board'
import { discard, pendingIn, post, usePosts } from '../send'
import { remember, rememberRoots, toggleMute, useMuted } from '../activity'
import { muteKey } from '../unread'
import { useThreadWidth, THREAD } from '../width'
import { SearchMessages } from './Search'
import { readable, roomName } from '../text'
import { useSlackHistory } from '../slack'
import { Composer } from './Composer'
import { ThreadSession } from './ThreadSession'
import { Message } from './Message'
import { Profile, type Selection, ShowProfile } from './Profile'
import { ProfilePanel } from './ProfilePanel'
import { PrivateAsk } from './PrivateAsk'
import { Rows } from './Rows'
import { userOf } from '../people'

const SLACK = serviceIcon('slack')

/** A channel or a direct message, and the thread open beside it. */
export function ChannelView({ channel, thread, message }: { channel: string; thread?: string; message?: string }) {
  const info = useBoard()
  if (info === undefined) return <Waiting />
  if (info === null) {
    return (
      <>
        <ViewBar />
        <EmptyState page className="flex-1" icon={MessageSquare} title="No channels here" description="This organization has no channels, or you're not signed in to it." />
      </>
    )
  }
  return <Conversation key={channel} info={info} channel={channel} thread={thread} wanted={message} />
}

function Waiting() {
  return (
    <>
      <ViewBar>
        <h1 className="sr-only">Channel</h1>
      </ViewBar>
      <Rows />
    </>
  )
}

function Conversation({ info, channel, thread, wanted }: { info: BoardInfo; channel: string; thread?: string; wanted?: string }) {
  const room = useDirectory().data?.rooms?.find((one) => one.path === channel)
  const direct = channel.startsWith('dm/')
  const title = direct ? (room ? roomName(room, info.me, info.people) : 'Direct message') : channel
  const other = direct && room?.members.length === 2 ? info.people.find((one) => one.actor !== info.me && inRoom(room, one.actor)) : undefined
  const [profile, setProfile] = useState<Selection>()
  // A search result or notification can lead to another message in this same conversation.
  useEffect(() => useNavigation.subscribe(({ route }, was) => {
    if (route !== was.route) setProfile(undefined)
  }), [])
  const closeProfile = () => {
    setProfile(undefined)
    const back = profile?.trigger
    if (back) requestAnimationFrame(() => back.focus({ preventScroll: true }))
  }
  const threads = useThreads(channel)
  const unread = useMarks((marks) => marks.paths.includes(channel))
  const inSlack = useSlackHistory().data?.[channel]
  // Looking at it reads it.
  useEffect(() => {
    read(channel)
    return left
  }, [channel, unread])
  useTitle(direct ? title : `#${title}`)
  const roots = rootsOf(threads.data)
  useEffect(() => { if (roots) rememberRoots(roots) }, [roots])
  // One further back than what is here opens as a thread.
  const away = wanted !== undefined && !thread && !!roots && !roots.some(({ message }) => message.id === wanted)
  useEffect(() => {
    if (away) replaceRoute('channel', { channel, thread: wanted, message: wanted })
  }, [away, channel, wanted])
  // The same one each time, or every message draws again.
  const reply = useCallback((id: string) => {
    setProfile(undefined)
    navigate('channel', { channel, thread: id })
  }, [channel])
  const [searching, setSearching] = useState(false)
  // Never beside a direct message or a private group.
  const agent = useQuery({ queryKey: ['private-ask'], queryFn: () => call('privateAsk.available'), staleTime: 300_000 }).data && !direct && !room
  const [asking, setAsking] = useState(false)
  const showingAsk = asking && !profile
  const toggleAsk = useCallback(() => {
    setProfile(undefined)
    setAsking(!showingAsk)
  }, [showingAsk])
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase()
      if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey || (key !== 'f' && !(key === 'j' && agent))) return
      event.preventDefault()
      if (key === 'f') setSearching(true)
      else toggleAsk()
    }
    window.addEventListener('keydown', press)
    return () => window.removeEventListener('keydown', press)
  }, [agent, toggleAsk])
  const tools = (
    <>
      <Mute channel={channel} />
      {inSlack && <Button variant="ghost" icon={SLACK} aria-label="Open history in Slack" size="sm" className="no-drag" onClick={() => void call('app.openExternal', { url: inSlack })}>History</Button>}
      {agent && <IconButton icon={Sparkles} label="Ask Nexus privately" shortcut={keyCaps('Mod+J')} size="sm" className="no-drag" aria-pressed={showingAsk} onClick={toggleAsk} />}
      <Members info={info} room={room} writers={(roots ?? []).map(({ message, last }) => (last ?? message).actor)} />
    </>
  )
  return (
    <ShowProfile.Provider value={setProfile}>
      <ViewBar border className={room?.synced ? '@container/top h-auto flex-wrap gap-y-0' : '@container/top'}>
        <Icon icon={direct ? Users : Hash} className="text-icon" />
        <h1 className="min-w-0 flex-1 truncate text-base leading-bar font-semibold" aria-label={title}>
          {other ? <Profile person={other} info={info} className="no-drag max-w-full truncate rounded-sm align-top hover:underline">{title}</Profile> : title}
        </h1>
        <IconButton icon={Search} label="Search messages" shortcut={keyCaps('Mod+F')} size="sm" className="no-drag" onClick={() => setSearching(true)} />
        {room?.synced && <span className="shrink-0 text-xs text-faint @max-[560px]/top:order-last @max-[560px]/top:basis-full @max-[560px]/top:pb-2">Direct message synced with Slack</span>}
        <div className="hidden @md/top:contents">{tools}</div>
        <Popover>
          <PopoverTrigger asChild>
            <IconButton icon={Ellipsis} label="More channel actions" size="sm" className="no-drag @md/top:hidden" />
          </PopoverTrigger>
          <PopoverContent align="end" className="flex w-auto items-center gap-1 p-1.5">{tools}</PopoverContent>
        </Popover>
      </ViewBar>
      <div className="@container relative flex min-h-0 flex-1">
        <div className={`flex min-w-0 flex-1 flex-col ${profile || thread || (asking && agent) ? '@max-3xl:invisible' : ''}`}>
          {threads.isPending ? (
            <Rows />
          ) : threads.isError && !roots ? (
            <EmptyState className="flex-1" title="Couldn't load the messages" description={threads.error.message} action={<Button onClick={() => void threads.refetch()}>Try again</Button>} />
          ) : (
            <Log channel={channel} count={roots!.length} to={wanted && (thread ?? wanted)}>
              {threads.hasNextPage && (
                <Button size="sm" variant="ghost" className="self-center text-muted-foreground" disabled={threads.isFetchingNextPage} onClick={() => void threads.fetchNextPage()}>
                  {threads.isFetchingNextPage ? 'Loading…' : threads.isFetchNextPageError ? "Couldn't load. Try again" : 'Open earlier messages'}
                </Button>
              )}
              {roots!.length === 0 && <EmptyState icon={MessageSquare} title="No messages yet" description="Write the first one." />}
              {roots!.map(({ message, replies }) => (
                <Message key={message.id} message={message} info={info} replies={replies} onReply={reply} wanted={message.id === wanted} />
              ))}
            </Log>
          )}
          <Composer channel={channel} people={info.people} placeholder={direct ? `Message ${title}` : `Message #${title}`} />
        </div>
        <div className={profile ? 'hidden' : 'contents'}>
          {asking && agent ? <PrivateAsk key={thread ?? ''} info={info} channel={channel} thread={thread} close={() => setAsking(false)} /> : thread && <Thread key={thread} info={info} channel={channel} id={thread} wanted={wanted} />}
        </div>
        {profile && <ProfilePanel key={profile.person.actor} selection={profile} info={info} close={closeProfile} />}
      </div>
      {searching && <SearchMessages channel={channel} info={info} close={() => setSearching(false)} />}
    </ShowProfile.Provider>
  )
}

function PendingText({ text }: { text: string }) {
  const people = useBoard()?.people
  return <p className="selectable text-base whitespace-pre-wrap opacity-60">{readable(text, (actor) => people?.find((item) => item.actor === actor)?.handle)}</p>
}

/** The messages, newest at the foot. It stays there as more come, unless the person scrolled up. `to`: the message to go to, once. */
function Log({ channel, re, count, to, children }: { channel: string; re?: string; count: number; to?: string; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  const atFoot = useRef(true)
  const pending = pendingIn(usePosts(), channel, re)
  const fromFoot = useRef(0)
  /** Where it was put last, or was when the browser told of a scroll. */
  const put = useRef(0)
  useLayoutEffect(() => {
    const log = box.current!
    // The person went up, and the browser has not told of it yet.
    const up = put.current - log.scrollTop
    if (up > 1 && log.scrollHeight - log.scrollTop - log.clientHeight >= 40) {
      atFoot.current = false
      fromFoot.current += up
    }
    log.scrollTop = atFoot.current ? log.scrollHeight : log.scrollHeight - fromFoot.current
    fromFoot.current = log.scrollHeight - log.scrollTop
    put.current = log.scrollTop
  }, [count, pending.length])
  // A long answer replaces a short "Thinking…" reply without changing the count.
  // Follow that resize only if the reader was at the bottom before it arrived.
  useLayoutEffect(() => {
    const log = box.current!
    const observer = new ResizeObserver(() => {
      if (atFoot.current && log.scrollTop >= put.current - 1) {
        log.scrollTop = log.scrollHeight
        put.current = log.scrollTop
        fromFoot.current = log.scrollHeight - log.scrollTop
      }
    })
    observer.observe(log.firstElementChild!)
    return () => observer.disconnect()
  }, [])
  const went = useRef<string>(undefined)
  useLayoutEffect(() => {
    if (went.current === to) return
    const log = box.current!
    const message = to && log.querySelector(`[data-message="${CSS.escape(to)}"]`)
    if (to && !message) return
    went.current = to
    if (!message) return
    message.scrollIntoView({ block: 'center' })
    atFoot.current = false
    fromFoot.current = log.scrollHeight - log.scrollTop
    put.current = log.scrollTop
  }, [to, count])
  return (
    <div
      ref={box}
      role="log"
      aria-label={re ? 'Replies' : 'Messages'}
      className="scroll-y flex min-h-0 flex-1 flex-col"
      onScroll={(e) => {
        const { scrollTop, scrollHeight, clientHeight } = e.currentTarget
        atFoot.current = scrollHeight - scrollTop - clientHeight < 40
        fromFoot.current = scrollHeight - scrollTop
        put.current = scrollTop
      }}
    >
      <div className={`mx-auto flex w-full max-w-lane flex-col gap-1 px-4 py-3 ${re ? '' : 'mt-auto'}`}>
        {children}
        {pending.map((one) => (
          <div key={one.key} className="flex flex-col gap-1 rounded-md px-2 py-1.5 pl-12">
            <PendingText text={one.text} />
            {one.failed ? (
              <div role="alert" className="flex items-center gap-2 text-xs text-destructive">
                Not sent. {one.failed}
                <Button size="sm" variant="ghost" onClick={() => void post(one)}>
                  Retry
                </Button>
                <Button size="sm" variant="ghost" onClick={() => discard(one.key)}>
                  Discard
                </Button>
              </div>
            ) : (
              <span className="text-xs text-faint">Sending…</span>
            )}
          </div>
        ))}
      </div>
    </div>
  )
}

function Mute({ channel, root }: { channel: string; root?: string }) {
  const muted = useMuted((all) => all[muteKey(channel, root)])
  const what = root ? 'thread' : channel.startsWith('dm/') ? 'conversation' : 'channel'
  return <IconButton icon={muted ? BellOff : Bell} label={`${muted ? 'Unmute' : 'Mute'} ${what}`} aria-pressed={!!muted} size="sm" className="no-drag" onClick={() => toggleMute(channel, root)} />
}

function Thread({ info, channel, id, wanted }: { info: BoardInfo; channel: string; id: string; wanted?: string }) {
  const { data, isPending, isError, error, refetch } = useThread(id)
  const target = useThreadTarget(channel)
  const lookup = useThreadSession(id, !!target && !!data && !data.message.deleted)
  const session = lookup.data
  // The service identifies answer cards even for readers who cannot see a session ID.
  const cards = new Set(session?.cards)
  const [width, setWidth] = useThreadWidth()
  // In a narrow window it covers the conversation, and the focus would stay on what is under it.
  const place = useRef<HTMLElement>(null)
  useEffect(() => place.current?.focus({ preventScroll: true }), [])
  useEffect(() => {
    if (data) remember(data.message.deleted ? [data.message] : [data.replies.at(-1) ?? data.message], true)
  }, [data])
  return (
    <aside ref={place} tabIndex={-1} aria-label="Thread" style={{ '--thread': `${width}px` } as React.CSSProperties} className="outline-none animate-arrive absolute inset-0 z-10 flex flex-col border-l border-border bg-cover @3xl:relative @3xl:bg-transparent @3xl:w-(--thread) @3xl:shrink-0">
      <Splitter side="right" value={width} min={THREAD.min} max={THREAD.max} onChange={setWidth} onReset={() => setWidth(THREAD.usual)} className="absolute inset-y-0 -left-0.5 z-10 hidden @3xl:block" />
      <div className="flex h-10 shrink-0 items-center gap-2 border-b border-border pr-2 pl-4">
        <h2 className="shrink-0 text-sm font-semibold">Thread</h2>
        <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{!channel.startsWith('dm/') && `#${channel}`}</span>
        <Mute channel={channel} root={id} />
        <IconButton icon={X} label="Close thread" size="sm" onClick={() => navigate('channel', { channel })} />
      </div>
      {isPending ? (
        <Rows />
      ) : isError && !data ? (
        <EmptyState className="flex-1" title="Couldn't load the thread" description={error.message} action={<Button onClick={() => void refetch()}>Try again</Button>} />
      ) : (
        <Log channel={channel} re={data!.message.id} count={data!.replies.length} to={wanted}>
          <Message message={data!.message} info={info} wanted={data!.message.id === wanted} />
          <div className="my-2 flex items-center gap-2 px-2 text-xs text-faint">
            {data!.replies.length === 1 ? '1 reply' : `${data!.replies.length} replies`}
            <div className="h-px flex-1 bg-border" />
          </div>
          {data!.replies.map((reply) => (
            <Message key={reply.id} message={reply} info={info} wanted={reply.id === wanted} answer={cards.has(reply.id)} />
          ))}
        </Log>
      )}
      {data && !data.message.deleted && <ThreadSession channel={channel} root={data.message.id} target={target} session={session} retryLookup={lookup.isError && !session ? () => void lookup.refetch() : undefined} />}
      {data && <Composer channel={channel} re={data.message.id} people={info.people} placeholder="Reply" />}
    </aside>
  )
}

const inRoom = (room: BoardRoom, actor: string) => room.members.some((id) => id === actor || id === userOf(actor))

/** Who reads a direct message, else who wrote here lately. */
function Members({ info, room, writers }: { info: BoardInfo; room?: BoardRoom; writers: readonly string[] }) {
  const [open, setOpen] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  const select = () => {
    setOpen(false)
    return button.current
  }
  const recent = [...new Set(writers.toReversed())]
  const shown = room ? info.people.filter((person) => inRoom(room, person.actor)) : recent.flatMap((actor) => info.people.find((person) => person.actor === actor) ?? [])
  const label = room ? 'Members' : 'Recent writers'
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Tooltip label={label}>
        <PopoverTrigger asChild>
          <Button ref={button} size="sm" variant="ghost" icon={Users} aria-label={`${label}, ${shown.length}`} className="no-drag">
            {shown.length}
          </Button>
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent align="end">
        <h2 className="mb-2 text-xs font-medium text-faint">{room ? 'In this conversation' : 'Wrote here recently'}</h2>
        {room && <p className="mb-3 max-w-60 text-sm text-muted-foreground">{room.synced ? 'Messages also appear in Slack.' : 'Messages stay in this Nexus conversation.'}</p>}
        <ul className="scroll-y flex max-h-64 flex-col gap-1.5">
          {shown.map((person) => (
            <li key={person.actor}>
              <Profile person={person} info={info} onSelect={select} className="flex w-full items-center gap-2 rounded-sm p-1 text-left hover:bg-hover">
                <PersonAvatar person={userOf(person.actor)} name={person.name} size={20} />
                <span className="min-w-0 flex-1 truncate">{person.name}</span>
                <span className="max-w-28 truncate text-xs text-faint">{person.actor === info.me ? 'You' : `@${person.handle}`}</span>
              </Profile>
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  )
}
