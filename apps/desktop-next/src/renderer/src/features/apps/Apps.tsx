import { useQuery } from '@tanstack/react-query'
import { SquarePen } from 'lucide-react'
import { useState } from 'react'
import { Loaded, PageSearch, Row, Section, Status } from '@/features/settings'
import { dollarsOf } from '@/lib/format'
import { navigate, useRoute } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import { AppPage } from './AppPage'
import { askToDeploy } from './deploy'
import { statusOf } from './status'

/** The apps that Nexus hosts for the organization. A member sees their own. */
export function Apps() {
  const route = useRoute()
  const id = route.name === 'settings' ? (route.params as { row?: string }).row : undefined
  return id?.startsWith('app_') ? <AppPage key={id} id={id} back={() => navigate('settings', { section: 'apps' })} /> : <List />
}

function List() {
  const [typed, setTyped] = useState('')
  const apps = useQuery({ queryKey: ['apps'], queryFn: () => call('apps.list'), refetchInterval: 30_000 })
  const words = typed.trim().toLowerCase()
  const found = apps.data?.filter(({ name, id }) => name.toLowerCase().includes(words) || id === words) ?? []
  return (
    <>
      {(apps.data?.length ?? 0) > 5 && <PageSearch label="Search apps" value={typed} onChange={(e) => setTyped(e.target.value)} />}
      <Section
        title="Hosted apps"
        action={
          <Button size="sm" icon={SquarePen} onClick={() => askToDeploy()}>
            Deploy with an agent
          </Button>
        }
      >
        <Loaded query={apps} what="your apps">
          {(all) => (
            <>
              {found.map((app) => {
                const { tone, word } = statusOf(app)
                return (
                  <Row key={app.id} label={app.name} hint={app.cost30d === undefined ? 'No costs yet' : `${dollarsOf(app.cost30d)} in the last 30 days`} open={() => navigate('settings', { section: 'apps', row: app.id })}>
                    <Status tone={tone}>{word}</Status>
                  </Row>
                )
              })}
              {found.length === 0 && <Row label={!all ? 'Your organization has no app hosting' : all.length ? 'No app matches' : 'No apps yet'} />}
            </>
          )}
        </Loaded>
      </Section>
    </>
  )
}
