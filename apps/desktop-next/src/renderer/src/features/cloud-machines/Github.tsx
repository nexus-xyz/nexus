import { ExternalLink } from 'lucide-react'
import { accountsOf, countOf, useGithubTrip } from '@/models/github'
import { Row, SHARED, useFailure } from '@/features/settings'
import { plain } from '@/models/desktop'
import { Button, Spinner } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'

const LOGO = <ServiceMark id="github" name="GitHub" />

/** What a cloud session can reach on GitHub, and the way to what is missing. It is the step of the first run, as one row. */
export function Github() {
  const { app, accounts, own, need, unread, waits, asked, error, start, open, again, stop } = useGithubTrip()
  const failure = useFailure(unread ? plain(unread).message : undefined, () => Promise.all([app.refetch(), accounts.refetch()]))
  if (failure.said) return <span hidden data-said />
  if (unread)
    return (
      <Row lead={failure.shared ? undefined : LOGO} label={failure.shared ? SHARED : 'GitHub'} hint={failure.shared ? plain(unread).message : `Couldn't check your GitHub connection. ${plain(unread).message}`}>
        <Button size="sm" loading={app.isFetching || accounts.isFetching} onClick={failure.retryAll}>
          Try again
        </Button>
      </Row>
    )
  if (waits)
    return (
      <Row
        lead={LOGO}
        label="GitHub"
        hint={
          <span role="status" className="flex items-center gap-2">
            <Spinner size={12} />
            {need === 'account' && asked ? 'Approve access in your browser' : 'Choose repositories in your browser'}
          </span>
        }
      >
        <Button size="sm" variant="ghost" onClick={stop}>
          Cancel
        </Button>
        <Button size="sm" icon={ExternalLink} onClick={again}>
          Open again
        </Button>
      </Row>
    )
  const repositories = app.data?.repositories ?? []
  const has = repositories.length > 0 && `${countOf(repositories.length)} from ${accountsOf(app.data!)}`
  const change = app.data?.installUrl
  const HINTS = {
    nothing: `${has}. Pushes and pull requests are made as ${own?.label}.`,
    // Someone else picked them, or they did: only who the person is there is missing.
    account: `${has ? `${has}. ` : ''}Connect your account, so pushes and pull requests are made in your name.`,
    repositories: 'Not connected. Cloud sessions need it to work on your repositories.',
    admin: `Connected as ${own?.label}. An owner or admin of your organization picks its repositories.`,
    'not-set-up': "GitHub isn't set up for Nexus here yet. An owner or admin can set it up.",
  }
  return (
    <Row lead={LOGO} label="GitHub" hint={error ? <span role="alert" className="text-destructive">{error}</span> : need ? HINTS[need] : 'Checking…'}>
      {(need === 'repositories' || need === 'account') && (
        <Button size="sm" onClick={start}>
          Connect GitHub
        </Button>
      )}
      {need === 'nothing' && change && (
        <Button size="sm" icon={ExternalLink} onClick={() => void open(change)}>
          Change on GitHub
        </Button>
      )}
    </Row>
  )
}
