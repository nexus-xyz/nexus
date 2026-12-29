import { ExternalLink, GitPullRequestArrow, KeyRound, ListChecks, type LucideIcon } from 'lucide-react'
import { plain } from '@/models/desktop'
import { AgentMark, Button, Icon, Spinner } from '@/ui'
import { accountsOf, countOf } from './githubAccounts'
import { on, settled, StepFrame } from './StepFrame'
import { useGithubTrip } from './useGithubTrip'

const REASONS: { icon: LucideIcon; title: string; about: string }[] = [
  { icon: ListChecks, title: 'Only the repositories you choose', about: 'Change the list on GitHub any time' },
  { icon: GitPullRequestArrow, title: 'You review every change', about: 'Before it becomes a pull request' },
  { icon: KeyRound, title: 'Your token stays off cloud machines', about: 'It is never saved there' },
]
/** One button and one way through the browser: which repositories, and who the person is there. */
export function Github() {
  const { app, accounts, own, need, unread, waits, asked, done, error, start, open, again, stop } = useGithubTrip()
  const next = () => {
    settled('github')
    on('github')
  }
  const repositories = app.data?.repositories ?? []
  const has = !!own || repositories.length > 0
  const off = need === 'not-set-up'
  const more = app.data?.installUrl
  return (
    <StepFrame
      step="github"
      title={done ? 'GitHub is connected' : 'Connect GitHub'}
      waits={waits}
      done={done}
      error={error ?? (unread && `Couldn't check your GitHub connection. ${plain(unread).message}`)}
      next={
        done || off
          ? { label: 'Continue', run: next }
          : unread
            ? { label: 'Try again', run: () => void Promise.all([app.refetch(), accounts.refetch()]), busy: app.isFetching || accounts.isFetching }
            : { label: waits ? 'Waiting for GitHub…' : 'Connect GitHub', run: start, busy: waits, disabled: !need }
      }
      body={
        off ? (
          <p className="rounded-md px-4 py-3 text-sm text-pretty text-muted-foreground bg-sunk shadow-sunk">GitHub isn&apos;t set up for Nexus here yet. You can continue: an owner or admin can set it up later in Settings.</p>
        ) : (
          <>
            {has && (
              <ul aria-label="Connected on GitHub" className="animate-arrive divide-y divide-border rounded-md px-4 bg-sunk shadow-sunk">
                {repositories.length > 0 && (
                  <Row title={countOf(repositories.length)} about={accountsOf(app.data!)} joins>
                    {more && (
                      <Button size="sm" icon={ExternalLink} onClick={() => void open(more)}>
                        Change on GitHub
                      </Button>
                    )}
                  </Row>
                )}
                {own && <Row title={own.label} about="Your account in cloud sessions" joins={!repositories.length} />}
              </ul>
            )}
            {!done && (
              <ul aria-label="What this does" className="flex flex-col gap-3.5">
                {REASONS.map(({ icon, title, about }) => (
                  <li key={title} className="flex items-center gap-3">
                    <span aria-hidden className="flex size-8 shrink-0 items-center justify-center rounded-control bg-control text-icon shadow-raised">
                      <Icon icon={icon} size={16} />
                    </span>
                    <span className="flex min-w-0 flex-col">
                      <span className="text-sm font-medium text-foreground">{title}</span>
                      <span className="text-xs text-pretty text-muted-foreground">{about}</span>
                    </span>
                  </li>
                ))}
              </ul>
            )}
            {need === 'admin' && <p className="px-1 text-sm text-pretty text-muted-foreground">An owner or admin of your organization picks its repositories. The repositories show here after that.</p>}
            {waits && (
              <div className="animate-arrive flex items-center gap-1.5 px-1">
                <p role="status" className="mr-auto flex items-center gap-2 text-sm text-muted-foreground">
                  <Spinner size={14} />
                  {need === 'account' && asked ? 'Approve access in your browser' : 'Choose repositories in your browser'}
                </p>
                <Button size="sm" icon={ExternalLink} onClick={again}>
                  Open again
                </Button>
                <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={stop}>
                  Cancel
                </Button>
              </div>
            )}
          </>
        )
      }
    >
      {done ? 'Cloud sessions can work on your repositories.' : 'Start sessions on your repositories, here and in the cloud.'}
    </StepFrame>
  )
}

function Row({ title, about, joins, children }: { title: string; about: string; joins?: boolean; children?: React.ReactNode }) {
  return (
    <li className="flex min-h-14 items-center gap-3 py-2">
      <span data-joins={joins ? 'github' : undefined} className="flex size-8 shrink-0 items-center justify-center rounded-control bg-control shadow-raised">
        <AgentMark of="github" size={16} />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-medium text-foreground">{title}</span>
        <span className="truncate text-xs text-muted-foreground">{about}</span>
      </span>
      {children}
    </li>
  )
}
