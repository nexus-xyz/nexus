import { useQuery } from '@tanstack/react-query'
import { Loaded, Note, Page } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { call, platform } from '@/services/platform'
import { useTitle } from '@/lib/useTitle'
import { Badge, Button, Tabs, TabsList, TabsTrigger } from '@/ui'
import { General } from './General'
import { Here } from './Here'
import { Instructions } from './Instructions'
import { Members } from './Members'
import { Secrets } from './Secrets'
import { Setup } from './Setup'

const TABS = { general: ['General', General], members: ['Members', Members], setup: ['Setup', Setup], secrets: ['Secrets', Secrets], instructions: ['Instructions', Instructions], here: ['This computer', Here] } as const

/** A project that Gateway keeps: what its sessions share, and who is in it. */
export function ProjectPage({ project: id, tab = 'general' }: { project: string; tab?: string }) {
  const project = useQuery({ queryKey: ['project', id], queryFn: () => call('projects.get', { project: id }), retry: false })
  const shown = tab in TABS ? (tab as keyof typeof TABS) : 'general'
  const Shown = TABS[shown][1]
  useTitle(project.data?.name)
  return (
    <Page title={project.data?.name ?? 'Project'} actions={<Button size="sm" onClick={() => navigate('home', { project: id })}>New session</Button>}>
      <Loaded query={project} what="this project">
        {(data) => (
          <>
            <div className="mb-6 flex flex-wrap items-center gap-2">
              <div className="max-w-full min-w-0">
                <Tabs activationMode="manual" value={shown} onValueChange={(next) => navigate('project', { project: id, tab: next })}>
                  <TabsList className="scroll-x scroll-edges-x max-w-full [&>[role=tab]]:shrink-0">
                    {Object.entries(TABS).filter(([key]) => key !== 'here' || platform().has.localEngine).map(([key, [label]]) => (
                      <TabsTrigger key={key} value={key}>
                        {label}
                      </TabsTrigger>
                    ))}
                  </TabsList>
                </Tabs>
              </div>
              {data.personal && <Badge>Only you</Badge>}
            </div>
            {!data.admin && shown !== 'here' && <Note>Only a project admin can change these.</Note>}
            {/* The tab's cards have h3 titles: this is the step between. */}
            <h2 className="sr-only">{TABS[shown][0]}</h2>
            <Shown project={data} />
          </>
        )}
      </Loaded>
    </Page>
  )
}
