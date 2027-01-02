import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { addToDraft, readDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { Button, Textarea } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { Head } from './Head'
import { instructionsPrompt } from './words'

/** What every session of the project reads first. */
export function Instructions({ project }: { project: GatewayProject }) {
  const read = useQuery({ queryKey: ['project-instructions', project.id], queryFn: () => call('projects.instructions', { project: project.id }), retry: false })
  const [text, setText] = useState<string>()
  const { save, status, busy } = useSave(['project-instructions', project.id])
  const data = read.data
  const draft = () => {
    const prompt = instructionsPrompt(project, data?.text ?? '')
    // What the person was writing there stays, over it.
    if (!readDraft('home').includes(prompt)) addToDraft('home', prompt)
    navigate('home', { project: project.id })
  }
  const edit = data && text === undefined && (
    <>
      <Button size="sm" variant="ghost" onClick={draft}>
        Draft in a session
      </Button>
      {project.admin && (
        <Button size="sm" onClick={() => setText(data.text)}>
          {data.text ? 'Edit' : 'Write instructions'}
        </Button>
      )}
    </>
  )
  return (
    <>
      <Head title="Instructions" hint="Every session in this project reads these first, before each repository's own agent files." action={<>{text === undefined && status}{edit}</>} />
      <Loaded query={read} what="the instructions" isEmpty={(found) => found === null} empty={<Note>Project instructions aren&apos;t available in this organization.</Note>}>
        {(found) => (
          <Section>
            {text !== undefined ? (
              <div className="flex flex-col gap-3 py-3">
                <Textarea autoFocus aria-label="Project instructions" rows={12} value={text} onChange={(event) => setText(event.target.value)} />
                <div className="flex items-center justify-end gap-2">
                  {status}
                  <Button size="sm" onClick={() => setText(undefined)}>
                    Cancel
                  </Button>
                  <Button size="sm" variant="primary" loading={busy} disabled={text === found?.text} onClick={() => void save(() => call('projects.saveInstructions', { project: project.id, text })).then((saved) => saved && setText(undefined))}>
                    Save
                  </Button>
                </div>
              </div>
            ) : found?.text ? (
              <div className="selectable py-3 text-base">
                <Markdown text={found.text} />
              </div>
            ) : (
              <Row label="No instructions yet" hint="Describe how to work in this project: commands to run, conventions to follow, who to ask." />
            )}
          </Section>
        )}
      </Loaded>
    </>
  )
}
