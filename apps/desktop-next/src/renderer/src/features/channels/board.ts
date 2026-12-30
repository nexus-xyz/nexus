import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { scopeKey } from '@/models/account'
import { useRoute } from '@/models/navigation'
import { debouncedWriter, readJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { queryClient, readAgain } from '@/services/query'
import { useMarks } from './access'
import { remember, useMuted } from './activity'
import { heard, markRead, type Marks, ringing } from './unread'
import { readable } from './text'

export { useBoard, useMarks } from './access'

export const useDirectory = () => useQuery({ queryKey: ['board', 'directory'], queryFn: () => call('board.directory') })
/** A channel's roots, in pages. `fetchNextPage` reads the ones before. */
export const useThreads = (channel: string) =>
  useInfiniteQuery({
    queryKey: ['board', 'threads', channel],
    queryFn: ({ pageParam }) => call('board.threads', { channel, before: pageParam || undefined }),
    initialPageParam: '',
    getNextPageParam: (page) => page.older ?? undefined,
  })
type Threads = NonNullable<ReturnType<typeof useThreads>['data']>
const roots = new WeakMap<Threads, Threads['pages'][number]['threads']>()
/** The roots, oldest first. Not a `select`: older ones go in front, and the query compares by place, so it would make each message anew. */
export function rootsOf(data: Threads | undefined) {
  if (!data) return undefined
  return roots.get(data) ?? roots.set(data, data.pages.toReversed().flatMap((page) => page.threads)).get(data)!
}
export const useThread = (id: string | undefined) => useQuery({ queryKey: ['board', 'thread', id], queryFn: () => call('board.thread', { id: id! }), enabled: !!id })
/** Only a public channel with an explicit subscription capability takes mentions. */
export function useThreadAvailability(channel: string) {
  const directory = useDirectory()
  const direct = channel.startsWith('dm/') || directory.data?.rooms?.some((room) => room.path === channel)
  const allowed = !direct && !!directory.data?.channels.includes(channel)
  const query = useQuery({
    queryKey: ['board', 'sessions'], queryFn: () => call('board.sessions'),
    enabled: allowed, staleTime: 300_000, retry: 1,
  })
  return {
    target: allowed ? query.data : null,
    checking: !direct && (directory.isPending || (allowed && query.isPending)),
    retry: !direct && directory.isError ? () => void directory.refetch()
      : allowed && query.isError ? () => void query.refetch() : undefined,
    direct,
  }
}
export const useThreadTarget = (channel: string) => useThreadAvailability(channel).target
export const useThreadSession = (root: string | undefined, ask: boolean) => useQuery({
  queryKey: ['board', 'session', root], queryFn: () => call('board.session', { root: root! }), enabled: ask && !!root, staleTime: 0,
})
export const refresh = (...key: string[]) => readAgain({ queryKey: ['board', ...key] })

const key = () => `board-unread|${scopeKey()}`

let onScreen: string | undefined
export function read(channel: string) {
  onScreen = channel
  clearUnread(channel)
}

export function clearUnread(channel?: string) {
  const marks = useMarks.getState()
  const paths = channel ? [channel] : marks.paths
  if (marks.paths.length && (!channel || marks.paths.includes(channel))) useMarks.setState(markRead(marks, channel))
  if (platform().has.desktop) for (const path of paths) void call('app.desktop.readChannel', { channel: path })
}

/** A direct message or a mention, told to the person. The app's main process tells it once, and not of what a window shows. */
function ring(message: BoardMessage) {
  if (!platform().has.desktop) return
  const people = queryClient.getQueryData<BoardInfo | null>(['board', 'open'])?.people ?? []
  const who = (actor: string) => people.find((one) => one.actor === actor)
  const name = message.author?.name || who(message.actor)?.name || 'Workspace member'
  const { channel } = message
  void call('app.desktop.tellMessage', {
    id: message.id,
    channel,
    thread: message.re ?? undefined,
    title: channel.startsWith('dm/') ? name : `${name} in #${channel}`,
    body: readable(message.text, (actor) => who(actor)?.handle) || 'Sent a file',
  })
}
export const left = () => void (onScreen = undefined)

/** Follows the board while the app runs: unread marks, and the lists and threads that are open. */
export function follow(me: string): () => void {
  let stopped = false
  const storage = key()
  const write = debouncedWriter(storage)
  const kept = () => readJson<Marks>(storage, { paths: [] }, (v): v is Marks => Array.isArray((v as Marks).paths))
  useMarks.setState(kept(), true)
  const keep = useMarks.subscribe((marks) => write(marks))
  if (onScreen && useMarks.getState().paths.includes(onScreen)) clearUnread(onScreen)
  // Another window read or marked a conversation. The place in the events stays each window's own.
  const elsewhere = (event: StorageEvent) => {
    if (event.key !== `nexus.${storage}` && event.key !== storage) return
    const { paths, mentions = [] } = kept()
    const now = useMarks.getState()
    if (paths.join('\n') !== now.paths.join('\n') || mentions.join('\n') !== (now.mentions ?? []).join('\n')) useMarks.setState({ paths, mentions })
  }
  window.addEventListener('storage', elsewhere)
  void (async () => {
    let wait = 1000
    while (!stopped) {
      try {
        const answer = await call('board.events', { after: useMarks.getState().cursor })
        if (stopped) return
        wait = 1000
        if (answer.lost) {
          useMarks.setState({ cursor: undefined })
          void refresh()
        }
        else useMarks.setState((marks) => ({ ...heard(marks, answer.events, me, onScreen, useMuted.getState()), cursor: answer.cursor }))
        remember(answer.events.flatMap(({ message }) => message ? [message] : []))
        ringing(answer.events, me, Date.now(), useMuted.getState()).forEach(ring)
        const known = queryClient.getQueryData<{ channels: string[]; rooms: { path: string }[] | null }>(['board', 'directory'])
        for (const { message, type } of answer.events) {
          if (!message) continue
          void refresh('threads', message.channel)
          void refresh('thread', message.re ?? message.id)
          if (message.re && (message.author?.agent || type === 'message.edited')) void refresh('session', message.re)
          if (known && !known.channels.includes(message.channel) && !known.rooms?.some((room) => room.path === message.channel)) void refresh('directory')
        }
      } catch {
        await new Promise((done) => setTimeout(done, wait))
        wait = Math.min(wait * 2, 30_000)
      }
    }
  })()
  return () => {
    stopped = true
    keep()
    window.removeEventListener('storage', elsewhere)
  }
}

/** The channel of the route on screen. */
export function useOpenChannel(): string | undefined {
  const route = useRoute()
  return (route.name as string) === 'channel' ? (route.params as { channel: string }).channel : undefined
}
