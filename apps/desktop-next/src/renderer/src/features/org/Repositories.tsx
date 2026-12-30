import { useQuery } from '@tanstack/react-query'
import { Loaded, Row, Section, useLinked, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import { useState } from 'react'
import { ReviewSettings } from './ReviewSettings'
import { day } from './format'

export function Repositories() {
  const data = useQuery({ queryKey: ['repositories'], queryFn: () => call('org.repositories') })
  const web = useWeb()
  const access = useAccess()
  const [repoName, setRepoName] = useState('')
  useLinked(data.data?.repositories, (one) => one.fullName, (one) => setRepoName(one.fullName))
  if (repoName && data.data?.repositories.some((item) => item.fullName === repoName)) return <ReviewSettings repo={repoName} back={() => setRepoName('')} />
  const admin = access.can('repositories.manage')
  return (
    <>
      <Loaded query={data} what="the repositories">
        {({ configured, installUrl, repositories }) =>
          !configured ? (
            <Section>
              <Row label="The Nexus GitHub App isn't set up yet" hint={admin ? undefined : "Ask your organization's owner or an admin to set it up."}>
                {admin && <Button onClick={() => web.open('/settings/github')}>Set up in the browser</Button>}
              </Row>
            </Section>
          ) : (
            <Section
              title="On GitHub"
              foot="Nexus can read their code and details but can't change them."
              anchor="repositories"
              action={
                admin &&
                installUrl && (
                  <Button size="sm" onClick={() => web.openUrl(installUrl)}>
                    Connect on GitHub
                  </Button>
                )
              }
            >
              {repositories.map((repo) => (
                <Row key={repo.fullName} label={repo.fullName} hint={[repo.branch, repo.account && `@${repo.account}`, repo.linkedAt && `linked ${day(repo.linkedAt)}`].filter(Boolean).join(' · ')}>
                  <Badge>{repo.private ? 'Private' : 'Public'}</Badge>
                  <Button size="sm" onClick={() => setRepoName(repo.fullName)}>Review settings</Button>
                </Row>
              ))}
              {repositories.length === 0 && <Row label="No repositories linked" hint={admin ? undefined : 'An owner or admin connects them.'} />}
            </Section>
          )
        }
      </Loaded>
    </>
  )
}
