import type { ChangedFile } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { queryClient, readAgain } from '@/services/query'
import { serverOf } from './server'

// One watch on a session's folder, however many views want it. A change reads again only what it can have changed.

/** A change is read this long after it stops, and in any case this long after it began. */
const SETTLE = 600
const AT_MOST = 2_000

const watches = new Map<string, { users: number; end(): void }>()

/** Returns how to stop. */
export function watchChanges(session: string, repo?: string): () => void {
  const id = `${session}\n${repo ?? ''}`
  const had = watches.get(id) ?? { users: 0, end: watch(session, repo) }
  had.users++
  watches.set(id, had)
  return () => {
    if (--had.users) return
    had.end()
    watches.delete(id)
  }
}

function watch(session: string, repo?: string) {
  let seen: Map<string, string> | undefined
  let page: ChangedFile[] = []
  const touched = new Set<string>()
  /** A file came or went, so the names have to be read again. */
  let names = false
  /** Nothing is known of what changed. */
  let all = false
  let timer: ReturnType<typeof setTimeout> | undefined
  let since = 0
  let first = true

  const read = () => {
    timer = undefined
    since = 0
    drop(session, all ? undefined : touched, names)
    touched.clear()
    names = all = false
  }
  const soon = () => {
    since ||= Date.now()
    clearTimeout(timer)
    timer = setTimeout(read, Math.max(0, Math.min(SETTLE, since + AT_MOST - Date.now())))
  }
  // Against the last commit: any change to the work tree moves it. The server refuses a watch with nothing to compare.
  // A watch that the server refuses says nothing: the refresh buttons still work.
  const subscription = core(serverOf(session)).watchSessionChanges({ session, repo, against: { kind: 'head' } }, (item) => {
    // What changed while nothing watched.
    if (item.kind === 'started') {
      page = []
      if (first) return void (first = false)
      seen = undefined
      all = names = true
      return soon()
    }
    if (item.kind !== 'push') return
    page.push(...item.push.files)
    if (item.push.more) return
    const now = new Map(page.map((file) => [file.path, file.status]))
    page = []
    const before = seen
    seen = now
    // The first list says where things stand. What a view read before it can be older: a file written between the two
    // is in this list and in no later one.
    if (!before) {
      if (isShown(session, repo, now)) return
      all = names = true
      return soon()
    }
    for (const path of [...before.keys(), ...now.keys()]) touched.add(path)
    names ||= before.size !== now.size || [...now].some(([path, status]) => before.get(path) !== status)
    soon()
  })
  return () => {
    clearTimeout(timer)
    subscription.end()
  }
}

/** Whether the work tree that the views read is the one of this list. Unknown while it is not read. */
function isShown(session: string, repo: string | undefined, now: ReadonlyMap<string, string>): boolean {
  const files = queryClient.getQueryData<{ files: ChangedFile[] }>(['workbench', session, 'git', repo ?? '', 'tree'])?.files
  return files ? files.length === now.size && files.every((file) => now.get(file.path) === file.status) : !now.size
}

/** Terminals, pull requests and saved commands are not the folder's files. A turn and a commit do not change. */
function drop(session: string, touched: ReadonlySet<string> | undefined, names: boolean) {
  void readAgain({
    queryKey: ['workbench', session],
    predicate: ({ queryKey: [, , kind, what, which] }) => {
      if (kind === 'git') return true
      if (kind === 'diffs') return !/^(turn|commit):/.test(String(which))
      if (kind !== 'files') return false
      if (what === 'file') return !touched || touched.has(String(which))
      if (what === 'list') return names
      return true
    },
  })
}
