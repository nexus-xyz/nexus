import { useEffect, useRef } from 'react'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import type { Against, ChangedFile, FileDiff, GitAction, SessionGit } from '@shared/nexus-kit/protocol/types'
import { queryClient, readAgain } from '@/services/query'
import { bySession, kept } from '../kept'
import { scopedStore } from '../scope'
import { runInTerminal } from './run'
import { offers, serverOf } from './server'
import { watchChanges } from './watch'
import { inSession } from '../change'
import { isStart, useLive } from '../sessions'
import { openTool } from '../pane'

// A session's changes and git, from its server.

export interface ChangesView {
  against: Against
  /** A repository inside a folder that has none of its own. */
  repo?: string
  split: boolean
  filter: string
  folded: Record<string, boolean>
  message: string
}

export const useChangesViews = scopedStore<Record<string, ChangesView>>(() => ({}))
/** What is there again after a restart: what is compared, what is folded, the filter and the commit message. */
const lasting = kept<Omit<ChangesView, 'message'>>('changes', { session: bySession })
const messages = kept<string>('commit', { words: true, session: bySession })

const usual = (session: string): ChangesView => ({
  against: { kind: offers(session, 'fullWorkspace') ? 'session' : 'head' },
  split: false,
  filter: '',
  folded: {},
  ...lasting.getState()[session],
  message: messages.getState()[session] ?? '',
})
const fallbacks = new Map<string, ChangesView>()

export function useChangesView(session: string): ChangesView {
  return useChangesViews((s) => s[session]) ?? fallbacks.get(session) ?? fallbacks.set(session, usual(session)).get(session)!
}
export function setChangesView(session: string, change: Partial<ChangesView>) {
  const next = { ...(useChangesViews.getState()[session] ?? fallbacks.get(session) ?? usual(session)), ...change }
  useChangesViews.setState({ [session]: next })
  const { message, ...rest } = next
  if ('message' in change) messages.put(session, message || undefined)
  if (Object.keys(change).some((part) => part !== 'message')) lasting.put(session, rest)
}

const againstKey = (against: Against) => (against.kind === 'turn' ? `turn:${against.turn}` : against.kind === 'commit' ? `commit:${against.id}` : against.kind)
const key = (session: string, ...rest: unknown[]) => ['workbench', session, ...rest]

export function useGit(session: string, repo?: string) {
  return useQuery({
    queryKey: key(session, 'git', repo ?? ''),
    queryFn: () => inSession(session, 'getSessionGit', { repo }),
    // One that no server has named yet has no folder.
    enabled: !isStart(session),
    staleTime: 2_000,
    refetchOnMount: true,
  })
}

export interface Tree {
  /** Every file that a commit would take now. */
  files: ChangedFile[]
  /** The paths that this session changed. Absent when the server cannot say. */
  own?: ReadonlySet<string>
}

async function changedFiles(session: string, against: Against, repo?: string) {
  const files: ChangedFile[] = []
  let cursor: string | undefined
  do {
    const page = await inSession(session, 'getSessionChanges', { against, repo, cursor })
    files.push(...page.files)
    cursor = page.next ?? undefined
  } while (cursor)
  return files
}

export async function readTree(session: string, repo?: string): Promise<Tree> {
  const readOwn = () => (offers(session, 'fullWorkspace') ? changedFiles(session, { kind: 'session' }, repo).then((list) => new Set(list.map((file) => file.path)), () => undefined) : undefined)
  const [files, own] = await Promise.all([changedFiles(session, { kind: 'head' }, repo), readOwn()])
  // The agent can write a file between the two answers: then it is in the first list only, and would pass for somebody else's.
  return { files, own: own && files.some((file) => !own.has(file.path)) ? await readOwn() : own }
}

/**
 * The work tree as it is now: the one place that says what is not committed. Its key lies under git's, so whatever
 * reads git again reads this again, and it watches the folder for as long as something shows it.
 */
export function useTree(session: string, repo: string | undefined, enabled: boolean) {
  const live = enabled && offers(session, 'fullWorkspace')
  useEffect(() => (live ? watchChanges(session, repo) : undefined), [session, repo, live])
  return useQuery({
    queryKey: key(session, 'git', repo ?? '', 'tree'),
    queryFn: () => readTree(session, repo),
    enabled: live,
    staleTime: 2_000,
    refetchOnMount: true,
    // Back from the person's own editor or terminal: a commit there changes no file that a watch would see.
    refetchOnWindowFocus: true,
  })
}

/**
 * Whether the repository has a remote, so that it can push and open a pull request. A server from before
 * `gitSetup` does not say: where git's other answers do not show one, git is asked. Where it cannot be asked, it is taken
 * to have one, and a push says what is wrong.
 */
export function useHasRemote(session: string, repo: string | undefined, git: SessionGit): boolean | undefined {
  const shown = !!git.upstream || !!git.baseBranch?.startsWith('origin/') || !!git.pullRequests?.length
  // A cloud session's machine took its code from GitHub, and Gateway never says (`passed_on`). Asking git there would
  // start a shell on that machine each time the session opens.
  const cloned = serverOf(session) === 'cloud'
  const can = offers(session, 'sharedCommands')
  const asked = useQuery({
    // Not under the session's own key: a change to its files does not ask again.
    queryKey: ['remote', session, repo ?? ''],
    queryFn: async () => {
      const at = repo ? `-C ${quoted(repo)} ` : ''
      const { code, output } = await runInTerminal(session, `git ${at}remote`)
      return code !== 0 || !!output.trim()
    },
    enabled: !git.remotes && !shown && !cloned && git.repository && can,
    staleTime: 5 * 60_000,
    retry: false,
  })
  if (git.remotes) return git.remotes.length > 0
  // Undefined: not known yet.
  return shown || cloned || !can || (asked.data ?? (asked.isError || undefined))
}

const quoted = (path: string) => `'${path.replaceAll("'", `'\\''`)}'`

/** The repository's own folder, the first of its work trees: where a branch of a worktree is merged. */
export function useMainFolder(session: string, repo: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: ['mainFolder', session, repo ?? ''],
    queryFn: async () => {
      const { code, output } = await runInTerminal(session, `git ${repo ? `-C ${quoted(repo)} ` : ''}worktree list --porcelain`)
      const folder = code === 0 ? /^worktree (.+?)\r?$/m.exec(output)?.[1] : undefined
      return folder ?? null
    },
    enabled: enabled && offers(session, 'sharedCommands'),
    staleTime: 5 * 60_000,
    retry: false,
  }).data
}

/** What brings `branch` into `base`, typed in any shell of that computer. */
export const bringCommands = (folder: string, base: string, branch: string) => [`git -C ${quoted(folder)} switch ${quoted(base)}`, `git -C ${quoted(folder)} merge ${quoted(branch)}`].join('\n')

/** More lines or characters than this are not drawn. */
const MAX_LINES = 20_000
const MAX_BYTES = 2 * 1024 * 1024

export interface Diffs {
  files: FileDiff[]
  /** There is more than the view draws. */
  cut: boolean
}

async function readDiffs(session: string, against: Against, repo?: string): Promise<Diffs> {
  const files: FileDiff[] = []
  let cursor: string | undefined
  let lines = 0
  let bytes = 0
  do {
    const page = await inSession(session, 'listSessionDiffs', { against, repo, cursor })
    for (const diff of page.diffs) {
      for (const hunk of diff.hunks) {
        lines += hunk.lines.length
        for (const line of hunk.lines) bytes += line.length
      }
      if (lines > MAX_LINES || bytes > MAX_BYTES) return { files, cut: true }
      files.push(diff)
    }
    cursor = page.next ?? undefined
  } while (cursor)
  return { files, cut: false }
}

/** The whole patch, read again soon after the agent or the person changes a file. */
export function useDiffs(session: string, against: Against, repo: string | undefined, enabled: boolean) {
  const what = againstKey(against)
  const query = useQuery({
    queryKey: key(session, 'diffs', repo ?? '', what),
    queryFn: () => readDiffs(session, against, repo),
    enabled,
    placeholderData: keepPreviousData,
    staleTime: 0,
  })
  // A turn and a commit do not change.
  const moves = enabled && against.kind !== 'turn' && against.kind !== 'commit'
  useEffect(() => (moves ? watchChanges(session, repo) : undefined), [session, repo, moves])
  return query
}

/** Whether the branch has work that its base does not: with none, there is nothing to ask. */
export const hasWork = (git: SessionGit) => git.base?.ahead !== 0 || !!git.uncommitted?.files
/** Whether the branch is on GitHub. A new branch can track the one that it started from, which is not itself. */
export const onGitHub = (git: SessionGit) => !!git.upstream && git.upstream.name !== git.baseBranch

/** An agent that commits or pushes changes git's state and no file, and nothing tells the app. */
export const readGitAgain = (session: string) => readAgain({ queryKey: key(session, 'git') })
/** What the agent committed or wrote in a turn shows when the turn ends, however short it was. */
export function useReadAfterTurns(session: string, on = true) {
  const loaded = useLive(session, (s) => s.loaded)
  const working = useLive(session, (s) => s.turn !== undefined)
  const ended = useLive(session, (s) => s.ended)
  const seen = useRef<{ ended?: string }>(undefined)
  useEffect(() => {
    if (!on) return
    if (!loaded || working) {
      if (loaded) seen.current ??= { ended }
      return
    }
    const before = seen.current
    seen.current = { ended }
    void readGitAgain(session)
    // The list too: a file that was there before the watch on the folder began is news to nobody.
    if (before && before.ended !== ended)
      void readAgain({ queryKey: key(session, 'diffs'), predicate: ({ queryKey }) => !/^(turn|commit):/.test(String(queryKey[4])) })
  }, [session, loaded, working, ended, on])
}
export const reload = (session: string) => readAgain({ queryKey: key(session) })

export async function runGit(session: string, action: GitAction, repo?: string): Promise<SessionGit> {
  const git = await inSession(session, 'runSessionGit', { action, repo })
  queryClient.setQueryData(key(session, 'git', repo ?? ''), git)
  // What is shown is read again before the action counts as done, so it never says the state before it.
  await reload(session)
  return git
}

export const openPullRequest = (session: string, title: string, body: string) =>
  inSession(session, 'openSessionPullRequest', { title, body })

/** The file that Changes goes to once it has it, because something outside it was pressed. */
export const useWantedFile = scopedStore<Record<string, { path: string } | undefined>>(() => ({}))

/** Opens Changes at what one turn did, and at one of its files. Where the turn is not kept apart, at the whole session. */
export async function showTurn(session: string, turn: string, seq: number, path?: string) {
  openTool(session, 'changes')
  const { repo } = useChangesViews.getState()[session] ?? usual(session)
  const git = await queryClient.fetchQuery({ queryKey: key(session, 'git', repo ?? ''), queryFn: () => inSession(session, 'getSessionGit', { repo }), staleTime: 2_000 }).catch(() => undefined)
  const against: Against = !offers(session, 'fullWorkspace') ? { kind: 'head' } : git?.recordedTurns?.includes(seq) ? { kind: 'turn', turn } : { kind: 'session' }
  setChangesView(session, { against, folded: {}, filter: '' })
  useWantedFile.setState({ [session]: path === undefined ? undefined : { path } })
}

/** The turns that `against` can name, oldest first, each with the number of its end. `recorded` numbers their `turnEnd` events. */
export function useTurns(session: string, recorded: readonly number[]) {
  return useQuery({
    queryKey: key(session, 'turns', recorded.join()),
    enabled: recorded.length > 0,
    staleTime: Infinity,
    queryFn: () =>
      Promise.all(
        recorded.slice(-30).map(async (seq) => {
          const { events } = await inSession(session, 'listSessionEvents', { after: seq - 1, limit: 1 })
          return { seq, turn: events[0]?.turn }
        }),
      ).then((turns) => turns.filter((one): one is { seq: number; turn: string } => typeof one.turn === 'string')),
  }).data
}
