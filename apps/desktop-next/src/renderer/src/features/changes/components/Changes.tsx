import { useEffect, useState } from 'react'
import { useLive, useWhole } from '@/models/sessions'
import { ChevronDown, Columns2, FileDiff as FileDiffIcon, ListTree, RotateCw, Rows2, Search } from 'lucide-react'
import type { Against, FileDiff as Diff, SessionGit } from '@shared/nexus-kit/protocol/types'
import { reload, runGit, setChangesView, useChangesView, useDiffs, useGit, useTurns, useReadAfterTurns, readGitAgain, useWantedFile } from '@/models/workbench/changes'
import { useFollow, useIsManual } from '@/models/workbench/follow'
import { usePhone } from '@/models/settings'
import { runInTerminal } from '@/models/workbench/run'
import { offers, sayError } from '@/models/workbench/server'
import { selectField } from '@/lib/selectField'
import { cn } from '@/lib/cn'
import { Button, EmptyState, Icon, IconButton, Menu, MenuCheckItem, MenuContent, MenuLabel, MenuTrigger, SearchField, Skeleton } from '@/ui'
import { CommitBar } from './CommitBar'
import { DiffList, FileMenu } from './DiffList'
import { GitBar } from './GitBar'
import { Counts, StatusLetter } from './marks'

/** What changed in the session's folder, and what to do with it. */
export function Changes({ session }: { session: string }) {
  const view = useChangesView(session)
  const phone = usePhone()
  const git = useGit(session, view.repo)
  useReadAfterTurns(session)
  const repository = git.data?.repository
  const diffs = useDiffs(session, view.against, view.repo, repository === true)
  const [finding, setFinding] = useState(false)
  const [listed, setListed] = useState(false)
  const [show, setShow] = useState<{ path: string }>()


  // Following the agent: go to the file it just changed.
  const target = useFollow((s) => s.target[session])
  const manual = useIsManual(session)
  // A view that following has just opened goes to the file too.
  const [followed, setFollowed] = useState<typeof target>()
  if (target !== followed && diffs.data) {
    setFollowed(target)
    const path = target?.tool === 'changes' && !manual ? target.path : undefined
    const file = path && diffs.data.files.find(({ file }) => path === file.path || path.endsWith(`/${file.path}`))
    if (file) setShow({ path: file.file.path })
  }

  // Pressed in the conversation: once what it is about is here.
  const wantedFile = useWantedFile((s) => s[session])
  const [went, setWent] = useState<typeof wantedFile>()
  const here = !!diffs.data && !diffs.isPlaceholderData
  if (wantedFile && wantedFile !== went && here) {
    setWent(wantedFile)
    const file = diffs.data.files.find(({ file }) => wantedFile.path === file.path || wantedFile.path.endsWith(`/${file.path}`))
    if (file) setShow({ path: file.file.path })
  }
  useEffect(() => {
    if (wantedFile && wantedFile === went) useWantedFile.setState({ [session]: undefined })
  }, [wantedFile, went, session])

  if (git.isPending)
    return (
      <div className="flex flex-col gap-3 p-4" aria-busy aria-label="Loading the changes">
        {[70, 90, 55, 80].map((width) => (
          <Skeleton key={width} width={`${width}%`} />
        ))}
      </div>
    )
  if (git.error)
    return <EmptyState className="h-full" title="Couldn't load the changes" description={sayError(git.error)} action={<Button onClick={() => void reload(session)}>Try again</Button>} />

  // A folder of several repositories: show the first until the person picks.
  const repositories = git.data.repositories ?? []
  if (!git.data.repository && !view.repo && repositories.length) {
    queueMicrotask(() => setChangesView(session, { repo: repositories[0]!.path, against: { kind: 'head' } }))
    return null
  }
  if (!git.data.repository) return <NoRepository session={session} />

  const all = diffs.data?.files ?? []
  const wanted = view.filter.trim().toLowerCase()
  const files = wanted ? all.filter(({ file }) => file.path.toLowerCase().includes(wanted)) : all
  const total = all.reduce((sum, { file }) => ({ added: sum.added + file.added, removed: sum.removed + file.removed }), { added: 0, removed: 0 })
  const commit = view.against.kind === 'commit' ? view.against.id : undefined

  return (
    <div
      className="@container flex h-full min-h-0 flex-col"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f' && !e.shiftKey) {
          e.preventDefault()
          e.stopPropagation()
          setFinding(true)
          selectField('Find in changes')
        }
      }}
    >
      <div className="flex h-10 phone:h-12 shrink-0 items-center gap-1 px-2">
        <Source session={session} git={git.data} against={view.against} />
        <span role="status" className="shrink-0 text-xs whitespace-nowrap text-muted-foreground">
          {diffs.isFetching && !diffs.data ? 'Loading…' : `${files.length === all.length ? '' : `${files.length} of `}${all.length} ${all.length === 1 ? 'file' : 'files'}`}
        </span>
        {/* The line counts give way first: each file says its own. */}
        <span className="shrink-0 @max-[340px]:hidden">
          <Counts {...total} />
        </span>
        <span className="flex-1" />
        <IconButton icon={Search} label="Find in changes" onClick={() => setFinding((f) => !f)} active={finding} />
        {/* A phone is too narrow for two columns of code. */}
        {!phone && <IconButton icon={view.split ? Rows2 : Columns2} label={view.split ? 'Unified view' : 'Split view'} onClick={() => setChangesView(session, { split: !view.split })} />}
        <IconButton icon={ListTree} label="File list" active={listed || !!wanted} onClick={() => setListed((l) => !l)} className="@[620px]:hidden" />
        <IconButton icon={RotateCw} label="Refresh" onClick={() => void reload(session)} busy={diffs.isFetching} />
      </div>
      {repositories.length > 0 || view.repo ? <RepoPicker session={session} repo={view.repo} /> : null}
      <GitBar key={`${session} ${view.repo ?? ''}`} session={session} repo={view.repo} git={git.data} />
      {diffs.error ? (
        <EmptyState className="flex-1" title="Couldn't load the changes" description={sayError(diffs.error)} action={<Button onClick={() => void reload(session)}>Try again</Button>} />
      ) : !diffs.data ? (
        <div className="flex flex-1 flex-col gap-3 p-4" aria-busy aria-label="Loading the changes">
          {[70, 90, 55].map((width) => (
            <Skeleton key={width} width={`${width}%`} />
          ))}
        </div>
      ) : all.length === 0 ? (
        <EmptyState className="flex-1" icon={FileDiffIcon} {...empty(view.against, git.data)} />
      ) : (
        <>
          {diffs.data.cut && <p className="shrink-0 bg-warning/14 px-3 py-1 text-xs text-foreground">This diff is too large, so only part of it is shown.</p>}
          <div className="flex min-h-0 flex-1 flex-col @[620px]:flex-row">
            <FileList session={session} back={back(view.against, git.data)} diffs={files} filter={all.length > 1 || view.filter ? view.filter : undefined} open={listed} onShow={(path) => (setListed(false), setChangesView(session, { folded: { ...view.folded, [path]: false } }), setShow({ path }))} />
            {files.length === 0 ? <EmptyState className="flex-1" title="No file matches" description={`No changed file has “${view.filter.trim()}” in its path.`} /> : <DiffList
              session={session}
              files={files}
              split={view.split && !phone}
              folded={view.folded}
              onFold={(path, folded) => setChangesView(session, { folded: { ...view.folded, [path]: folded } })}
              place={commit && `of commit ${commit.slice(0, 7)}`}
              show={show}
              finding={finding}
              onCloseFind={() => setFinding(false)}
              back={back(view.against, git.data)}
            />}
          </div>
        </>
      )}
      <CommitBar session={session} repo={view.repo} git={git.data} message={view.message} shown={diffs.data && new Set(diffs.data.files.map(({ file }) => file.path))} />
    </div>
  )
}

/** Beside the diff when there is room, else above it on demand. */
function FileList({ session, back, diffs, filter, open, onShow }: { session: string; back?: string; diffs: readonly Diff[]; filter?: string; open: boolean; onShow(path: string): void }) {
  return (
    <div className={cn('shrink-0 flex-col border-border @[620px]:flex @[620px]:max-h-none @[620px]:w-56 @[620px]:border-r @[620px]:border-b-0', open ? 'flex max-h-52 border-b' : 'hidden')}>
      {filter !== undefined && (
        <SearchField aria-label="Filter by path" placeholder="Filter by path" value={filter} onChange={(e) => setChangesView(session, { filter: e.target.value })} onKeyDown={(e) => e.key === 'Escape' && setChangesView(session, { filter: '' })} className="mx-2 my-1 h-7 shrink-0" />
      )}
      <ul aria-label="Changed files" className="scroll-y min-h-0 flex-1 px-1 pb-1">
      {diffs.map((diff) => {
        const { path, status, added, removed } = diff.file
        const slash = path.lastIndexOf('/')
        return (
          <li key={path} className="[content-visibility:auto] [contain-intrinsic-height:28px]">
            <FileMenu session={session} diff={diff} back={back}>
            <button type="button" title={path} onClick={() => onShow(path)} className="transition-state flex h-7 w-full items-center gap-2 px-2 text-left text-sm rounded-control hover:bg-hover">
              <StatusLetter status={status} />
              <span className="min-w-0 flex-1 truncate">
                <span className="text-foreground">{path.slice(slash + 1)}</span>
                <span className="ml-2 text-xs text-faint">{path.slice(0, Math.max(slash, 0))}</span>
              </span>
              <Counts added={added} removed={removed} />
            </button>
            </FileMenu>
          </li>
        )
      })}
      </ul>
    </div>
  )
}

/** What a discarded change goes back to in this view. A past turn or commit is not the files as they are. */
function back(against: Against, git: SessionGit): string | undefined {
  if (against.kind === 'head') return 'at the last commit'
  if (against.kind === 'session') return 'before this session'
  if (against.kind === 'base') return git.baseBranch ? `on ${git.baseBranch}` : 'on the base branch'
  return undefined
}

function empty(against: Against, git: SessionGit): { title: string; description?: string } {
  switch (against.kind) {
    case 'turn':
      return { title: 'No changes in this turn.' }
    case 'base':
      return { title: git.baseBranch ? `No changes against ${git.baseBranch}.` : 'No changes against the base branch.' }
    case 'head':
      return { title: 'Nothing uncommitted.' }
    case 'commit':
      return { title: 'This commit changed no files.' }
    default:
      return { title: 'No changes yet', description: 'Files the agent edits show here.' }
  }
}

/** What the changes are compared with. */
function Source({ session, git, against }: { session: string; git: SessionGit; against: Against }) {
  const full = offers(session, 'fullWorkspace')
  const turns = useTurns(session, (full && git.recordedTurns) || []) ?? []
  const commits = full ? (git.commits ?? []) : []
  const base = git.baseBranch ? `Against ${git.baseBranch}` : 'Against the base branch'
  const pick = (next: Against) => {
    setChangesView(session, { against: next, folded: {} })
    void readGitAgain(session)
  }
  const turnNumber = against.kind === 'turn' ? turns.findIndex((one) => one.turn === against.turn) + 1 : 0
  const label =
    against.kind === 'session' ? 'This session' : against.kind === 'head' ? 'Uncommitted changes' : against.kind === 'base' ? base : against.kind === 'turn' ? `Turn ${turnNumber || ''}` : (commits.find((c) => c.id === against.id)?.subject ?? against.id.slice(0, 7))
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" className="min-w-0 shrink" aria-label={`Showing: ${label}`}>
          <span className="truncate">{label}</span>
          <Icon icon={ChevronDown} size={12} className="text-icon" />
        </Button>
      </MenuTrigger>
      <MenuContent width={280} className="max-h-96 overflow-y-auto">
        <MenuCheckItem checked={against.kind === 'head'} onSelect={() => pick({ kind: 'head' })}>
          Uncommitted changes
        </MenuCheckItem>
        <MenuCheckItem checked={against.kind === 'base'} onSelect={() => pick({ kind: 'base' })}>
          {base}
        </MenuCheckItem>
        {full && (
          <MenuCheckItem checked={against.kind === 'session'} onSelect={() => pick({ kind: 'session' })}>
            This session
          </MenuCheckItem>
        )}
        {turns.length > 0 && <MenuLabel>Turns, newest first</MenuLabel>}
        <Turns session={session} turns={turns} against={against} onPick={pick} />
        {commits.length > 0 && <MenuLabel>Commits (newest {commits.length})</MenuLabel>}
        {commits.slice(0, 100).map((commit) => (
          <MenuCheckItem key={commit.id} checked={against.kind === 'commit' && against.id === commit.id} onSelect={() => pick({ kind: 'commit', id: commit.id })}>
            <span className="mr-2 font-mono text-xs text-faint">{commit.id.slice(0, 7)}</span>
            {commit.subject}
          </MenuCheckItem>
        ))}
      </MenuContent>
    </Menu>
  )
}

/** The turns by the first words of what was asked, newest first. Only the open menu reads the messages. */
function Turns({ session, turns, against, onPick }: { session: string; turns: readonly { seq: number; turn: string }[]; against: Against; onPick(next: Against): void }) {
  const rows = useLive(session, (s) => s.settled)
  useWhole(session)
  const asked = rows.flatMap((row) => (row.kind === 'user' && row.seq !== undefined ? [{ seq: row.seq, text: row.text }] : []))
  return turns
    .map(({ seq, turn }, i) => {
      // What started the turn: the first message after the end of the one before.
      const words = asked.find((one) => one.seq < seq && one.seq > (turns[i - 1]?.seq ?? 0))?.text.trim().split('\n')[0]
      return (
        <MenuCheckItem key={turn} checked={against.kind === 'turn' && against.turn === turn} onSelect={() => onPick({ kind: 'turn', turn })}>
          {words ? <><span className="mr-2 text-faint">{i + 1}</span>{words}</> : `Turn ${i + 1}`}
        </MenuCheckItem>
      )
    })
    .reverse()
}

function RepoPicker({ session, repo }: { session: string; repo?: string }) {
  const root = useGit(session)
  return (
    <div className="shrink-0 px-2 pb-1">
      <Menu>
        <MenuTrigger asChild>
          <Button size="sm" variant="ghost" aria-label="Repositories">
            {repo}
            <Icon icon={ChevronDown} size={12} className="text-icon" />
          </Button>
        </MenuTrigger>
        <MenuContent width={220}>
          <MenuLabel>Repositories</MenuLabel>
          {root.data?.repositories?.map((r) => (
            <MenuCheckItem key={r.path} checked={r.path === repo} hint={r.uncommitted?.files ? `${r.uncommitted.files} changed` : undefined} onSelect={() => setChangesView(session, { repo: r.path, against: { kind: 'head' }, folded: {} })}>
              {r.path}
            </MenuCheckItem>
          ))}
        </MenuContent>
      </Menu>
    </div>
  )
}

function NoRepository({ session }: { session: string }) {
  const [failure, setFailure] = useState<string>()
  const [running, setRunning] = useState(false)
  const init = async () => {
    setRunning(true)
    setFailure(undefined)
    try {
      if (offers(session, 'gitSetup')) await runGit(session, { kind: 'init' })
      else {
        const { code, output } = await runInTerminal(session, 'git init')
        if (code !== 0) setFailure(output || 'git init failed.')
        await reload(session)
      }
    } catch (error) {
      setFailure(sayError(error))
    }
    setRunning(false)
  }
  return (
    <EmptyState
      className="h-full"
      icon={FileDiffIcon}
      title="Not a git repository"
      description={failure ?? 'With git, the changes of each turn show here.'}
      action={
        offers(session, 'gitSetup') || offers(session, 'sharedCommands') ? (
          <Button loading={running} onClick={() => void init()}>
            {failure ? 'Try again' : 'Run git init'}
          </Button>
        ) : undefined
      }
    />
  )
}
