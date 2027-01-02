import { useQuery } from '@tanstack/react-query'
import type { ComponentType } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { Loaded, Page } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { call, platform } from '@/services/platform'
import { useTitle } from '@/lib/useTitle'
import { Badge, Button } from '@/ui'
import { General } from './General'
import { ReadOnly } from './Head'
import { Here } from './Here'
import { Instructions } from './Instructions'
import { Members } from './Members'
import { Memory } from './Memory'
import { Repositories } from './Repositories'
import { Secrets } from './Secrets'
import { SectionNav, SectionPick } from './SectionNav'
import { sectionOf } from './sections'
import { Setup } from './Setup'
import { TrustPage } from './TrustPage'

const VIEWS: Record<string, ComponentType<{ project: GatewayProject }>> = { general: General, repositories: Repositories, members: Members, setup: Setup, secrets: Secrets, instructions: Instructions, memory: Memory, trust: TrustPage, here: Here }

/** A project that Gateway keeps: what its sessions share, and who is in it. One page for each, in a list beside it. */
export function ProjectPage({ project: id, tab }: { project: string; tab?: string }) {
  const project = useQuery({ queryKey: ['project', id], queryFn: () => call('projects.get', { project: id }), retry: false })
  const local = platform().has.localEngine
  const shown = sectionOf(tab, local)
  const Shown = VIEWS[shown.id]!
  const pick = (next: string) => navigate('project', { project: id, tab: next })
  useTitle(project.data?.name)
  return (
    <Page
      title={project.data?.name ?? 'Project'}
      fill
      actions={
        <>
          {project.data?.personal && <Badge>Only you</Badge>}
          <Button size="sm" onClick={() => navigate('home', { project: id })}>New session</Button>
        </>
      }
    >
      <div className="@container flex h-full min-h-0">
        <SectionNav shown={shown} local={local} onPick={pick} />
        <div className="scroll-y min-h-0 flex-1">
          <div className="mx-auto max-w-180 px-8 pt-6 pb-16 phone:px-4">
            <SectionPick shown={shown} local={local} onPick={pick} />
            <Loaded query={project} what="this project">
              {(data) => (
                <ReadOnly.Provider value={!data.admin && !shown.local}>
                  <Shown project={data} />
                </ReadOnly.Provider>
              )}
            </Loaded>
          </div>
        </div>
      </div>
    </Page>
  )
}
