import { useEffect } from 'react'
import { useInfiniteQuery, useQuery } from '@tanstack/react-query'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { scopeKey, useSignedIn } from '@/models/account'
import { useRoute } from '@/models/navigation'
import { onScopeReset, scopedStore } from '@/models/scope'
import { debouncedWriter, readJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { heard, type Marks, ringing } from './unread'
import { readable } from './text'

/** The person's board, or null when there are no channels for them. Undefined until it is known. */
export function useBoard(): BoardInfo | null | undefined {
  const signedIn = useSignedIn() !== null
  const query = useQuery({ queryKey: ['board', 'open'], queryFn: () => call('board.open'), enabled: signedIn, staleTime: 300_000 })
  return signedIn ? query.data : null
}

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
/** Whether "@nexus" starts sessions in this channel. Never in a direct message. */
export function useTakesSessions(channel: string): boolean {
  const room = useDirectory().data?.rooms?.some((one) => one.path === channel)
  const enabled = useQuery({ queryKey: ['board', 'sessions'], queryFn: () => call('board.sessions'), staleTime: 300_000 }).data
  return !!enabled && !room && !channel.startsWith('dm/')
}
export const useThreadSession = (root: string, ask: boolean) => useQuery({ queryKey: ['board', 'session', root], queryFn: () => call('board.session', { root }), enabled: ask })
export const refresh = (...key: string[]) => queryClient.invalidateQueries({ queryKey: ['board', ...key] })

export const useMarks = scopedStore<Marks>(() => ({ paths: [] }))
const key = () => `board-unread|${scopeKey()}`
let write = debouncedWriter(key())

let onScreen: string | undefined
export function read(channel: string) {
  onScreen = channel
  const { paths, mentions = [] } = useMarks.getState()
  if (paths.includes(channel)) useMarks.setState({ paths: paths.filter((path) => path !== channel), mentions: mentions.filter((path) => path !== channel) })
  if (platform().has.desktop) void call('app.desktop.readChannel', { channel })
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

let stop: (() => void) | undefined
onScopeReset(() => stop?.())

/** Follows the board while the app runs: unread marks, and the lists and threads that are open. */
function follow(me: string): () => void {
  let stopped = false
  const storage = key()
  write = debouncedWriter(storage)
  const kept = () => readJson<Marks>(storage, { paths: [] }, (v): v is Marks => Array.isArray((v as Marks).paths))
  useMarks.setState(kept(), true)
  const keep = useMarks.subscribe((marks) => write(marks))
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
        if (answer.lost) useMarks.setState({ cursor: undefined })
        else useMarks.setState((marks) => ({ ...heard(marks, answer.events, me, onScreen), cursor: answer.cursor }))
        ringing(answer.events, me, Date.now()).forEach(ring)
        const known = queryClient.getQueryData<{ channels: string[]; rooms: { path: string }[] | null }>(['board', 'directory'])
        for (const { message } of answer.events) {
          if (!message) continue
          void refresh('threads', message.channel)
          void refresh('thread', message.re ?? message.id)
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
    stop = undefined
  }
}

/** Whether a direct message or a mention waits: what is addressed to the person is all the rail marks. */
export function useUnreadDirect(): boolean {
  const info = useBoard()
  const me = info?.me
  useEffect(() => {
    if (!me) return
    stop?.()
    stop = follow(me)
    return () => stop?.()
  }, [me])
  return useMarks((marks) => marks.paths.some((path) => path.startsWith('dm/')) || !!marks.mentions?.length)
}

/** The channel of the route on screen. */
export function useOpenChannel(): string | undefined {
  const route = useRoute()
  return (route.name as string) === 'channel' ? (route.params as { channel: string }).channel : undefined
}
