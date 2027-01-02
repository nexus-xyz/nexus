import { useQuery } from '@tanstack/react-query'
import type { GatewayProject } from '@shared/rest/projects'
import { DangerRow, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { readCloudProjects } from '@/models/sessions'
import { call, platform } from '@/services/platform'
import { Head } from './Head'
import { Ready } from './Ready'
import { StackedField } from './Saved'
import { TrustTile } from './TrustTile'

/** The first page of a project: its name and description, how ready it is for new sessions, and how to delete it. */
export function General({ project }: { project: GatewayProject }) {
  const { id, name, admin, personal } = project
  const { orgName } = useAccess()
  const org = orgName || 'the organization'
  const described = useQuery({ queryKey: ['project-description', id], queryFn: () => call('projects.description', { project: id }), retry: false })
  // Null: the server keeps none. A member sees the field when there is something to read.
  const about = typeof described.data === 'string' && (admin || described.data) ? described.data : null
  return (
    <>
      <Head title="Overview" hint="What this project is, and how ready it is for new sessions." />
      <Section>
        <StackedField
          label="Name"
          hint={personal ? 'Only you see it' : `Everyone in ${org} sees it`}
          field="Project name"
          value={name}
          may={admin}
          refresh={[['project', id]]}
          onSave={(next) => call('projects.rename', { project: id, name: next }).then(readCloudProjects)}
        />
        {about !== null && (
          <StackedField
            label="Description"
            hint="Up to 2,000 characters"
            field="Project description"
            value={about}
            placeholder="What it's for: the product, the team, where to start"
            empty
            max={2000}
            may={admin}
            refresh={[['project-description', id]]}
            onSave={(text) => call('projects.saveDescription', { project: id, text })}
          />
        )}
      </Section>
      <Ready project={project}>{platform().has.localEngine && <TrustTile project={id} />}</Ready>
      {admin && (
        <Section title="Danger zone">
          <DangerRow
            label="Delete this project"
            hint={personal ? "Removes it from your projects. Sessions on your computers aren't deleted." : `Removes it for everyone in ${org}. Sessions on people's computers aren't deleted.`}
            action="Delete project"
            confirm={{
              title: personal ? `Delete ${name}?` : `Delete ${name} from ${org}?`,
              body: `${personal ? '' : `It is deleted for everyone in ${org}. `}Its members, secrets, setup and repository links are deleted. This can't be undone.`,
              run: async () => {
                await call('projects.delete', { project: id })
                navigate('home')
                notify(`${name} was deleted`)
                void readCloudProjects()
              },
            }}
          />
        </Section>
      )}
    </>
  )
}
