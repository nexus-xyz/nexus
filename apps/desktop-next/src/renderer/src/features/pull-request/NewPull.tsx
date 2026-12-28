import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Sparkles } from 'lucide-react'
import type { SessionGit } from '@shared/nexus-kit/protocol/types'
import { isPushDenied, NameFields, useName, PushDenied } from '@/features/git-setup'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { knownSession } from '@/models/sessions'
import type { OverlayProps } from '@/models/registry'
import { openPullRequest, reload, useGit, useTree } from '@/models/workbench/changes'
import { namesOf } from '@/lib/names'
import { draft, useCanDraft, wantsName } from '@/models/workbench/gitSetup'
import { sayError } from '@/models/workbench/server'
import { Button, Dialog, FieldLabel, Input, Textarea } from '@/ui'
import { titleFor } from './title'

/** The form for a pull request of the session's branch, opened from the Changes pane and the top bar. */
export function NewPull({ session, close }: OverlayProps<'pull.new'>) {
  const git = useGit(session).data
  return git ? <Form session={session} git={git} onClose={close} /> : null
}

function Form({ session, git, onClose }: { session: string; git: SessionGit; onClose(): void }) {
  const [title, setTitle] = useState(() => titleFor(git, knownSession(session)?.row.title))
  const [body, setBody] = useState('')
  const uncommitted = useTree(session, undefined, true).data?.files.map((file) => file.path) ?? []
  const open = useMutation({
    mutationFn: () => openPullRequest(session, title.trim(), body),
    onSuccess: ({ url, number }) => {
      onClose()
      void reload(session).catch(failed("Couldn't refresh Git"))
      if (number) navigate('pull', { session, number: String(number) })
      else notify('Pull request opened', { tone: 'success', description: url })
    },
  })
  // What the person typed since they asked stays.
  const words = useMutation({
    mutationFn: async () => ({ was: { title, body }, now: await draft(session, 'pullRequest') }),
    onSuccess: ({ was, now }) => {
      setTitle((typed) => (typed === was.title ? now.title : typed))
      setBody((typed) => (typed === was.body ? (now.body ?? '') : typed))
    },
  })
  const canDraft = useCanDraft(session)
  const nameless = wantsName(open.error)
  const name = useName(session, () => open.mutate())
  return (
    <Dialog
      open
      onOpenChange={(next) => !next && onClose()}
      title="Open pull request"
      cancel="Cancel"
      description={`${uncommitted.length ? `Commits ${uncommitted.length} uncommitted ${uncommitted.length === 1 ? 'file' : 'files'} (${namesOf(uncommitted)}), ` : ''}${uncommitted.length ? 'pushes' : 'Pushes'} ${git.branch} and opens a pull request into ${git.baseBranch?.replace(/^origin\//, '')}, with your GitHub sign-in.`}
      footer={
        nameless ? (
          <Button variant="primary" loading={name.saving} disabled={!name.ready || !title.trim()} onClick={name.save}>
            Save and open pull request
          </Button>
        ) : (
          <>
            {canDraft && !body.trim() && (
              <Button icon={Sparkles} loading={words.isPending} title="Writes the title and the description from the changes. Uses credits." onClick={() => words.mutate()}>
                Generate
              </Button>
            )}
            <Button variant="primary" loading={open.isPending} disabled={!title.trim()} onClick={() => open.mutate()}>
              Open pull request
            </Button>
          </>
        )
      }
    >
      <FieldLabel label="Title">
        <Input autoFocus value={title} onChange={(e) => setTitle(e.target.value)} />
      </FieldLabel>
      <FieldLabel label="Description">
        <Textarea value={body} onChange={(e) => setBody(e.target.value)} />
      </FieldLabel>
      {nameless && (
        <>
          <p className="text-sm text-muted-foreground">Git puts a name and an email on each commit, and has none yet.</p>
          <NameFields of={name} />
        </>
      )}
      {words.error && (
        <p role="alert" className="selectable text-sm text-destructive">
          Couldn&apos;t generate the text. {sayError(words.error)}
        </p>
      )}
      {isPushDenied(open.error) && <PushDenied error={open.error} busy={open.isPending} onRetry={() => open.mutate()} />}
      {open.error && !nameless && !isPushDenied(open.error) && (
        <p role="alert" className="selectable text-sm whitespace-pre-wrap text-destructive">
          Couldn&apos;t open the pull request. {sayError(open.error)}
        </p>
      )}
    </Dialog>
  )
}
