import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { Note, Row, Section, Status } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button, Switch } from '@/ui'
import { type Folder, together, useFolders } from './folders'
import { Head } from './Head'
import { answer } from './trust'
import { trustProject } from './trustActions'

const said = (trusted: boolean | null | undefined) => (trusted === true ? 'Trusted' : trusted === false ? "Don't trust" : 'Asks each time')

/** Whether agents may use the project's own settings here, for all its folders at once or one by one. */
export function TrustPage({ project }: { project: GatewayProject }) {
  const folders = useFolders(project.id)
  const [busy, setBusy] = useState(false)
  const all = together(folders.map(({ settings }) => settings && settings.trusted === true))
  const trusted = folders.filter(({ settings }) => settings?.trusted === true).length
  const flip = (next: boolean) => {
    setBusy(true)
    // It says by itself how it went, and carries Trust to the cloud copies.
    void trustProject(project.id, next).finally(() => setBusy(false))
  }
  return (
    <>
      <Head title="Trust" hint="When you trust this project, agents use its repositories' own settings, run their hooks and servers, and can start other sessions, without asking first. Only you see this: it's kept on this computer." />
      {folders.length === 0 ? (
        <Note>
          None of {project.name}&apos;s folders is on this computer yet.{' '}
          <Button size="sm" variant="ghost" className="-my-1" onClick={() => navigate('project', { project: project.id, tab: 'here' })}>
            Go to This computer
          </Button>
        </Note>
      ) : (
        <>
          <Section>
            <Row label={`Trust ${project.name}`} hint={all === 'mixed' ? `${trusted} of ${folders.length} folders are trusted. Turning this on trusts all of them.` : 'Applies to every folder of this project on this computer.'}>
              <Switch label={`Trust ${project.name}`} checked={all === true} disabled={busy || all === undefined} onCheckedChange={flip} />
            </Row>
          </Section>
          <Section title="Folders on this computer" hint="Set one folder on its own.">
            {folders.map((folder) => <FolderRow key={folder.id} folder={folder} />)}
          </Section>
          <Section title="Cloud sessions">
            <Row label="Trust goes to this project's cloud machines" hint="While a folder here is trusted and none says Don't trust, cloud sessions of this project start trusted, so their agents don't stop to ask. Don't trust never goes to the cloud." />
          </Section>
        </>
      )}
    </>
  )
}

function FolderRow({ folder: { id, path, settings, failed } }: { folder: Folder }) {
  const client = useQueryClient()
  const [error, setError] = useState<string>()
  const set = (trusted: boolean) => {
    setError(undefined)
    call('local.trustFolder', { project: id, trusted }).then(
      () => {
        answer(id, trusted)
        return client.invalidateQueries({ queryKey: ['folder', id] })
      },
      (why: Error) => setError(`Couldn't change trust for this folder: ${why.message}`),
    )
  }
  return (
    <Row label={<span className="font-mono text-sm break-all">{path}</span>} hint={error ?? failed ?? (settings && <Status tone={settings.trusted ? 'good' : 'quiet'}>{said(settings.trusted)}</Status>)}>
      {settings && <Switch label={`Trust the folder ${path}`} checked={settings.trusted === true} onCheckedChange={set} />}
    </Row>
  )
}
