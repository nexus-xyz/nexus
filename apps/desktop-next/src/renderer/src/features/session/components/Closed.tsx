import type { ReactNode } from 'react'
import { READ_ONLY_WORDS } from '@shared/cloud-read/words'
import { STOPPED_WORDS } from '@shared/planLogins'
import { agentOf } from '@/lib/format'
import { LocalBanner } from '@/features/local-banner'
import { useFiles } from '@/features/composer'
import { useDraft } from '@/models/drafts'
import { openOverlay } from '@/models/overlay'
import { cancelSignInOnceMore, canRestore, signInOnceMore, updateSession, useLive, useNeverRan, useSessionRow, useSigningInAgain } from '@/models/sessions'
import { useKeptBack, useUnsettled } from '@/models/sessions/ended'
import { stop } from '@/models/sessions/stopHold'
import { Button } from '@/ui'
import type { Why } from '../closed'
import { goOn } from '../goOn'

/** What stands in place of the message box. It loads with the first session that has it. */
export function Closed({ session, why }: { session: string; why: Why }) {
  const row = useSessionRow(session)
  const name = row?.where.name
  if (why === 'held') return <LocalBanner />
  if (why === 'away') return <Line>{name ?? 'That computer'} is offline. You see the last saved version, and can send messages when it&apos;s back online.</Line>
  if (why === 'reads') return <Line>{READ_ONLY_WORDS}</Line>
  if (why === 'person') return <PersonOnly session={session} />
  if (why === 'removed') return <StartsAnother session={session} project={row?.project ?? undefined} button="ready" words={`${agentOf(row ?? {})} was removed from your agents. You can still read this session.`} />
  if (why === 'stopped') return <StartsAnother session={session} project={row?.project ?? undefined} button="ready" words={STOPPED_WORDS} />
  if (why === 'ended') return <Ended session={session} project={row?.project ?? undefined} />
  if (why === 'folder') return <StartsAnother session={session} project={row?.project ?? undefined} button="ready" words="You can only read this session here. Its folder isn't available to this app." />
  if (why === 'gone') return <StartsAnother session={session} project={row?.project ?? undefined} button="ready" words="This session's folder is gone. You can still read the conversation." />
  return (
    <Line>
      This session is archived.
      {canRestore(row) ? (
        <Button size="sm" onClick={() => void updateSession(session, { archived: false })}>
          Restore
        </Button>
      ) : (
        <Button size="sm" onClick={() => openOverlay('delete-session', { session })}>
          Delete…
        </Button>
      )}
    </Line>
  )
}

function Ended({ session, project }: { session: string; project?: string }) {
  const began = useLive(session, (s) => !s.loaded || s.settled.length > 0)
  const queue = useLive(session, (s) => s.queue)
  // The messages that were not sent stand over it, with the button that takes all of it to a new session (NotSent.tsx).
  const above = useNeverRan(session, queue).length > 0
  // Until then a press could leave words behind.
  const open = useUnsettled(session, queue)
  return <StartsAnother session={session} project={project} button={above ? undefined : open ? 'waits' : 'ready'} words={began ? 'This session ended.' : "This session didn't start."} />
}

/** Nothing more can be said in this one. What was typed here goes along to a new one, and the line says so. */
function StartsAnother({ session, project, words, button }: { session: string; project?: string; words: string; button?: 'ready' | 'waits' }) {
  const typing = useDraft(session)
  const attached = useFiles(session).length > 0
  const kept = useKeptBack(session)
  return (
    <Line>
      <span className="text-pretty">
        {words}
        {attached && ' Your attachments move to the new session.'}
        {(typing || kept) && (attached ? ' What you wrote here comes along.' : ' Your draft moves to the new session.')}
      </span>
      {button && (
        <Button size="sm" loading={button === 'waits'} onClick={() => goOn(session, project)}>
          New session
        </Button>
      )}
    </Line>
  )
}

/** They can still read, stop and delete it. */
function PersonOnly({ session }: { session: string }) {
  const running = useLive(session, (s) => s.turn !== undefined)
  const signs = useSigningInAgain()
  return (
    <Line>
      <span className="min-w-0 basis-80 text-pretty">
        This session runs on a personal plan, so only its owner can continue it. {signs ? 'Continue in your browser. If nothing opened, cancel and try again.' : "If it's yours, sign in to Nexus again."}
      </span>
      {running && (
        <Button size="sm" onClick={() => void stop(session)}>
          Stop
        </Button>
      )}
      <Button size="sm" loading={signs} onClick={() => void signInOnceMore()}>
        Sign in again
      </Button>
      {signs && (
        <Button size="sm" variant="ghost" onClick={cancelSignInOnceMore}>
          Cancel
        </Button>
      )}
    </Line>
  )
}

const Line = ({ children }: { children: ReactNode }) => (
  <div role="status" className="animate-arrive flex min-h-12 flex-wrap items-center justify-center gap-3 rounded-lg bg-well px-4 py-2.5 text-center text-sm text-muted-foreground">
    {children}
  </div>
)
