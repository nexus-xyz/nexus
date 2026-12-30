import { useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Sparkles } from 'lucide-react'
import type { ChangedFile, SessionGit } from '@shared/nexus-kit/protocol/types'
import { isPushDenied, NameFields, PushDenied, useName } from '@/features/git-setup'
import { runGit, setChangesView, useChangesViews, useHasRemote, useTree } from '@/models/workbench/changes'
import { draft, useCanDraft, wantsName } from '@/models/workbench/gitSetup'
import { sayError } from '@/models/workbench/server'
import { keyCaps } from '@/models/keys'
import { Button, Dialog, IconButton, Input, MenuItem, SplitButton } from '@/ui'
import { useAim } from '@/ui/aim'
import { namesOf } from '@/lib/names'

/**
 * What a commit would take, its message, and Commit. The engine's commit takes every changed file, so the bar says the
 * true number, names what the view does not show, and asks before it takes what the session did not change. Picking
 * files goes here when the commit takes paths.
 */
export function CommitBar({ session, repo, git, message, shown }: { session: string; repo?: string; git: SessionGit; message: string; shown?: ReadonlySet<string> }) {
  const remote = useHasRemote(session, repo, git)
  const tree = useTree(session, repo, git.repository)
  const going = tree.data?.files
  // A server that cannot name the files still says how many.
  const total = going ? { files: going.length, ...sum(going) } : tree.isLoading ? undefined : (git.uncommitted ?? { files: 0, added: 0, removed: 0 })
  const count = total?.files ?? 0
  const unseen = going && shown ? going.filter((file) => !shown.has(file.path)) : []
  const same = count > 0 && shown?.size === count && !unseen.length
  const [asking, setAsking] = useState<{ push: boolean; others: ChangedFile[] }>()
  const [moved, setMoved] = useState(false)
  // A field that somebody writes in stays, also when the files turn out to be none.
  const [writing, setWriting] = useState(false)
  const commit = useMutation({
    mutationFn: async ({ push, text }: { push: boolean; text: string }) => {
      const now = await runGit(session, { kind: 'commit', message: text.trim() }, repo)
      // The person may already be writing the next message.
      if ((useChangesViews.getState()[session]?.message ?? message) === text) setChangesView(session, { message: '' })
      if (!push) return now
      try {
        return await runGit(session, { kind: 'push' }, repo)
      } catch (error) {
        if (isPushDenied(error)) throw error
        throw new Error(`Committed, but couldn't push. ${sayError(error)}`, { cause: error })
      }
    },
  })
  // The commit is made already: only the push is asked again.
  const again = useMutation({ mutationFn: () => runGit(session, { kind: 'push' }, repo), onSuccess: () => commit.reset() })
  const denied = isPushDenied(commit.error)
  // Words that the person typed meanwhile stay.
  const words = useMutation({
    mutationFn: () => draft(session, 'commit', repo),
    onSuccess: ({ title }) => void (!useChangesViews.getState()[session]?.message.trim() && setChangesView(session, { message: title })),
  })
  // From the press on, while the files are read again too: a second click starts nothing.
  const checking = useRef(false)
  const ready = !!message.trim() && count > 0 && !commit.isPending
  const submit = async (push: boolean) => {
    if (!ready || checking.current) return
    checking.current = true
    setMoved(false)
    // Read again before it: a file that the person has not heard of does not go in unannounced.
    const read = going && (await tree.refetch()).data
    const now = read?.files
    const others = read?.own ? read.files.filter((file) => !read.own!.has(file.path)) : []
    checking.current = false
    if (now?.some((file) => !going!.some(({ path }) => path === file.path))) return setMoved(true)
    if (others.length) return setAsking({ push, others })
    // `mutate` says at once that it is pending; `ready` holds from here.
    checking.current = true
    commit.mutate({ push, text: message }, { onSettled: () => (checking.current = false) })
  }
  const canDraft = useCanDraft(session)
  const note = moved ? 'More files just changed. Review them, then commit.' : commit.error ? (wantsName(commit.error) || denied ? undefined : sayError(commit.error)) : words.error ? `Couldn't generate a message. ${sayError(words.error)}` : commit.isSuccess ? `Committed on ${commit.data.branch ?? 'HEAD'}.` : undefined
  return (
    <div data-bottom-bar className="flex shrink-0 flex-col gap-2 border-t border-border px-3 py-2">
      {/* The bar on top says how many files there are. Said again only when a commit takes another number. */}
      <p className={same ? 'sr-only' : 'text-xs text-muted-foreground'}>{!total ? 'Loading…' : count === 0 ? 'Nothing to commit' : `${count} ${count === 1 ? 'file' : 'files'} to commit`}</p>
      {unseen.length > 0 && (
        <div className="flex items-start gap-2 text-xs text-foreground">
          <p className="line-clamp-2 min-w-0 flex-1 [overflow-wrap:anywhere]" title={unseen.map((file) => file.path).join('\n')}>
            Also included, but not shown above: {namesOf(unseen.map((file) => file.path))}
          </p>
          <button type="button" className="shrink-0 rounded-sm underline underline-offset-2 hover:text-muted-foreground" onClick={() => setChangesView(session, { against: { kind: 'head' }, filter: '', folded: {} })}>
            Show
          </button>
        </div>
      )}
      {/* Nothing to commit needs no field. Words that are written already stay in sight. */}
      {(!total || count > 0 || message || writing) && <div className="flex flex-wrap justify-end gap-1.5">
        <Input
          aria-label="Commit message"
          placeholder="Commit message"
          value={message}
          onChange={(e) => {
            // Resetting a pending mutation would detach its onSettled and leave Commit blocked.
            if (!commit.isPending) commit.reset()
            words.reset()
            setMoved(false)
            setChangesView(session, { message: e.target.value })
          }}
          onFocus={() => setWriting(true)}
          onBlur={() => setWriting(false)}
          onKeyDown={(e) => e.key === 'Enter' && !e.repeat && !e.nativeEvent.isComposing && void submit(!!remote && (e.metaKey || e.ctrlKey))}
          className="min-w-28 flex-1 text-sm"
        />
        {count > 0 && !message && canDraft && <IconButton icon={Sparkles} label="Generate message (uses credits)" busy={words.isPending} onClick={() => words.mutate()} />}
        <SplitButton
          variant={ready || commit.isPending ? 'primary' : 'secondary'}
          loading={commit.isPending}
          disabled={!ready}
          onClick={() => void submit(false)}
          more="More ways to commit"
          menu={remote && <MenuItem keys={keyCaps('Mod+Enter')} onSelect={() => void submit(true)}>Commit & push</MenuItem>}
        >
          Commit
        </SplitButton>
      </div>}
      {note && (
        <p role="status" className={`selectable max-h-24 overflow-auto text-xs whitespace-pre-wrap ${commit.error || words.error ? 'text-destructive' : 'text-muted-foreground'}`}>
          {note}
        </p>
      )}
      {denied && <PushDenied error={again.error ?? commit.error} busy={again.isPending} onRetry={() => again.mutate()} />}
      {wantsName(commit.error) && <GitName session={session} close={() => commit.reset()} go={() => commit.mutate(commit.variables!)} />}
      {asking && (
        <Ask
          files={count}
          others={asking.others}
          push={asking.push}
          close={() => setAsking(undefined)}
          go={() => {
            setAsking(undefined)
            checking.current = true
            commit.mutate({ push: asking.push, text: message }, { onSettled: () => (checking.current = false) })
          }}
        />
      )}
    </div>
  )
}

/** Git made no commit, because it knows no name. The person gives one, and the commit goes on. */
function GitName({ session, close, go }: { session: string; close(): void; go(): void }) {
  const name = useName(session, go)
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Name and email for Git"
      cancel="Cancel"
      description="Git puts a name and an email on each commit, and has none yet."
      footer={
        <Button variant="primary" loading={name.saving} disabled={!name.ready} onClick={name.save}>
          Save and commit
        </Button>
      }
    >
      <NameFields of={name} />
    </Dialog>
  )
}

function Ask({ files, others, push, close, go }: { files: number; others: ChangedFile[]; push: boolean; close(): void; go(): void }) {
  const aim = useAim(others.map((file) => file.path).join('\n'))
  const one = others.length === 1
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Commit ${files} ${files === 1 ? 'file' : 'files'}?`}
      description={`Also commits ${others.length} ${one ? 'file' : 'files'} that this session didn't change:`}
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" {...aim(go)}>
            {`Commit ${files} ${files === 1 ? 'file' : 'files'}${push ? ' & push' : ''}`}
          </Button>
        </>
      }
    >
      <ul className="selectable scroll-y max-h-48 overflow-y-auto font-mono text-xs [overflow-wrap:anywhere]">
        {others.map((file) => (
          <li key={file.path}>{file.path}</li>
        ))}
      </ul>
    </Dialog>
  )
}

const sum = (files: ChangedFile[]) => files.reduce((all, file) => ({ added: all.added + file.added, removed: all.removed + file.removed }), { added: 0, removed: 0 })
