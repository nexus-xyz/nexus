import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import type { GatewayProject, ProjectSetup } from '@shared/rest/projects'
import { Loaded, Row, Section, Status, useSave } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { addToDraft, readDraft } from '@/models/drafts'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { age } from '@/lib/format'
import { Button, Textarea } from '@/ui'
import { Head } from './Head'
import { DEFAULT_SCRIPT, setupPrompt, setupTone, setupWords, who } from './words'

export function Setup({ project }: { project: GatewayProject }) {
  // Gateway says only how a check ended, so a running one is asked for again.
  const setup = useQuery({ queryKey: ['project-setup', project.id], queryFn: () => call('projects.setup', { project: project.id }), retry: false, refetchInterval: ({ state }) => (state.data?.status === 'verifying' ? 3_000 : false) })
  const saving = useSave(['project-setup', project.id])
  const [checking, setChecking] = useState(false)
  const check = () => {
    setChecking(true)
    void saving.save(() => call('projects.checkSetup', { project: project.id }))
  }
  const again = project.admin && setup.data && setup.data.status !== 'verifying' && (
    <Button size="sm" loading={checking && saving.busy} disabled={saving.busy} onClick={check}>
      Check again
    </Button>
  )
  return (
    <>
      <Head title="Setup" hint="A cloud machine clones the repositories, runs this script with the project's secrets, then starts the agent. Sessions on a computer don't run it." action={again} />
      <Loaded query={setup} what="the setup">
        {(data) => <Known project={project} setup={data} saving={saving} checking={checking} setChecking={setChecking} />}
      </Loaded>
    </>
  )
}

function Known({ project, setup, saving, checking, setChecking }: { project: GatewayProject; setup: ProjectSetup; saving: ReturnType<typeof useSave>; checking: boolean; setChecking(checking: boolean): void }) {
  const [script, setScript] = useState<string>()
  const { save, status, busy, error } = saving
  const store = (script: string) => {
    setChecking(false)
    void save(() => call('projects.saveSetup', { project: project.id, script })).then((saved) => saved && setScript(undefined))
  }
  const old = setup.checkedAt === undefined ? '' : age(setup.checkedAt, now())
  const words = setupWords(setup, old && (old === 'now' ? 'just now' : `${old} ago`))
  const next = setup.version + 1
  const inSession = () => {
    const prompt = setupPrompt(project, setup)
    // What the person was writing there stays, over it.
    if (!readDraft('home').includes(prompt)) addToDraft('home', prompt)
    navigate('home', { project: project.id })
  }
  return (
    <>
      <Section title="Check" action={checking && error && <span role="alert" className="text-sm text-destructive">Couldn&apos;t check. {error}</span>}>
        <Row label={<Status tone={setupTone[words.tone]}>{words.label}</Status>} hint={words.detail}>
          {project.admin && setup.needsGithub && (
            <Button size="sm" onClick={() => navigate('settings', { section: 'connections', row: 'github' })}>
              Connect GitHub
            </Button>
          )}
          {project.admin && setup.status === 'failed' && !setup.needsGithub && (
            <Button size="sm" onClick={() => navigate('project', { project: project.id, tab: 'secrets' })}>
              Add a secret
            </Button>
          )}
          {setup.status === 'failed' && !setup.needsGithub && (
            <Button size="sm" onClick={inSession}>
              Fix it in a session
            </Button>
          )}
        </Row>
      </Section>
      <Section
        title="Setup script"
        action={
          script === undefined && (
            <>
              {!checking && status}
              {setup.status !== 'failed' && (
                <Button size="sm" variant="ghost" onClick={inSession}>
                  {setup.script ? 'Change it in a session' : 'Write it in a session'}
                </Button>
              )}
              {project.admin && (
                <Button size="sm" onClick={() => setScript(setup.script || DEFAULT_SCRIPT)}>
                  {setup.script ? 'Edit' : 'Write your own'}
                </Button>
              )}
            </>
          )
        }
      >
        {script === undefined ? (
          setup.script ? (
            <pre className="selectable max-h-96 overflow-auto py-3 font-mono text-sm">{setup.script}</pre>
          ) : (
            <>
              <Row label="Nexus default" hint="Installs what each repository's lockfile asks for. It skips what it can't install, so the agent still starts." />
              <pre className="selectable max-h-96 overflow-auto py-3 font-mono text-sm text-muted-foreground">{DEFAULT_SCRIPT}</pre>
            </>
          )
        ) : (
          <div className="flex flex-col gap-3 py-3">
            <Textarea autoFocus aria-label="Setup script" rows={10} spellCheck={false} className="font-mono" value={script} onChange={(event) => setScript(event.target.value)} />
            <div className="flex items-center justify-end gap-2">
              {!checking && status}
              <Button size="sm" onClick={() => setScript(undefined)}>
                Cancel
              </Button>
              <Button size="sm" variant="primary" loading={!checking && busy} disabled={busy || !script.trim() || script === setup.script} onClick={() => store(script)}>
                Save version {next}
              </Button>
            </div>
          </div>
        )}
      </Section>
      {setup.version > 0 && <Versions project={project.id} setup={setup} />}
    </>
  )
}

function Versions({ project, setup }: { project: string; setup: ProjectSetup }) {
  const versions = useQuery({ queryKey: ['project-setup', project, 'versions'], queryFn: () => call('projects.setupVersions', { project }), retry: false })
  const people = useQuery({ queryKey: ['project-candidates'], queryFn: () => call('projects.candidates'), retry: false }).data
  // Only a history: without it the page still says which version runs.
  if (!versions.data?.length) return null
  return (
    <Section title="Versions" foot="New cloud sessions use the newest version, even if its check failed.">
      {versions.data.map(({ version, by, at }) => (
        <Row key={version} label={`Version ${version}`} hint={[by && who(people?.find(({ id }) => id === by), { id: by }), at !== undefined && age(at, now())].filter(Boolean).join(' · ')}>
          <span className="text-sm text-muted-foreground">{version === setup.checkedVersion ? 'Passed' : version === setup.version ? (setup.status === 'failed' ? 'Failed' : setup.status === 'verifying' ? 'Checking' : 'Not checked') : ''}</span>
        </Row>
      ))}
    </Section>
  )
}
