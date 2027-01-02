import { useQuery } from '@tanstack/react-query'
import { Trash2 } from 'lucide-react'
import { type FormEvent, useRef, useState } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { confirm, FormRow, Loaded, Row, Section, Status, useSave } from '@/features/settings'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { age } from '@/lib/format'
import { Button, IconButton, Input } from '@/ui'
import { Head } from './Head'
import { namedIn, secretNameOf, secretNameOk, who } from './words'

/** Names only: no route gives a value back. */
export function Secrets({ project }: { project: GatewayProject }) {
  const secrets = useQuery({ queryKey: ['project-secrets', project.id], queryFn: () => call('projects.secrets', { project: project.id }), retry: false })
  const people = useQuery({ queryKey: ['project-candidates'], queryFn: () => call('projects.candidates'), retry: false }).data
  const [editing, setEditing] = useState<string>()
  // Only a hint on the rows: a script can also read a secret in a way this doesn't see.
  const script = useQuery({ queryKey: ['project-setup', project.id], queryFn: () => call('projects.setup', { project: project.id }), retry: false }).data?.script ?? ''
  return (
    <>
      <Head title="Secrets" hint="Cloud sessions get them as environment variables. No one can view a saved value, not even admins." action={project.admin && editing === undefined && <Button size="sm" onClick={() => setEditing('')}>Add a secret</Button>} />
      <Loaded query={secrets} what="the secrets">
        {(rows) => (
          <Section title={rows.length === 1 ? '1 secret' : `${rows.length} secrets`}>
            {editing !== undefined && <Edit key={editing} project={project.id} name={editing} onDone={() => setEditing(undefined)} />}
            {rows.map(({ name, by, at }) => (
            <Row key={name} label={<span className="font-hint">{name}</span>} hint={[by && `Changed by ${who(people?.find(({ id }) => id === by), { id: by })}`, at !== undefined && age(at, now())].filter(Boolean).join(' · ')}>
              {namedIn(script, name) && <Status>Named in setup</Status>}
              {project.admin && (
                <>
                  <Button size="sm" aria-label={`Replace ${name}`} onClick={() => setEditing(name)}>
                    Replace
                  </Button>
                  <IconButton
                    icon={Trash2}
                    size="sm"
                    label={`Delete ${name}`}
                    onClick={() => confirm({ title: `Delete ${name}?`, body: `New sessions in ${project.name} won't get it.${namedIn(script, name) ? " The project's setup script names it, so the next setup check may fail." : ''} This can't be undone.`, action: 'Delete', danger: true, run: () => call('projects.removeSecret', { project: project.id, name }) })}
                  />
                </>
              )}
            </Row>
          ))}
          {rows.length === 0 && editing === undefined && <Row label={`No secrets in ${project.name} yet`} />}
          </Section>
        )}
      </Loaded>
    </>
  )
}

/** The value lives in the field alone: not in state, a draft or a cache. It is gone from the page once it is sent. */
function Edit({ project, name: replaces, onDone }: { project: string; name: string; onDone(): void }) {
  const [name, setName] = useState(replaces)
  const [invalid, setInvalid] = useState<'name' | 'value'>()
  const value = useRef<HTMLInputElement>(null)
  const { save, status, busy } = useSave(['project-secrets', project])
  const submit = async (event: FormEvent) => {
    event.preventDefault()
    const secret = value.current?.value ?? ''
    if (!secretNameOk(name)) return setInvalid('name')
    if (!secret) return setInvalid('value')
    setInvalid(undefined)
    value.current!.value = ''
    if (await save(() => call('projects.setSecret', { project, name, value: secret }))) onDone()
  }
  return (
    <form onSubmit={(event) => void submit(event)} className="py-2">
      <FormRow label="Name" error={invalid === 'name' ? "Use upper case letters, digits and _. It can't start with a digit." : undefined}>
        {(id) => <Input id={id} aria-invalid={invalid === 'name'} autoFocus={!replaces} disabled={!!replaces} value={name} placeholder="SENTRY_DSN" onChange={(event) => {
          setName(secretNameOf(event.target.value))
          if (invalid === 'name') setInvalid(undefined)
        }} />}
      </FormRow>
      <FormRow label="Value" hint={replaces ? 'New sessions use this value. Sessions that are already running keep the old one.' : 'Encrypted when you save. No one can view it again.'} error={invalid === 'value' ? 'A secret needs a value.' : undefined}>
        {(id) => <Input id={id} ref={value} aria-invalid={invalid === 'value'} onChange={() => invalid === 'value' && setInvalid(undefined)} autoFocus={!!replaces} type="password" autoComplete="off" spellCheck={false} placeholder="Paste the value" />}
      </FormRow>
      <div className="flex items-center justify-end gap-2 pb-2">
        {status}
        <Button size="sm" type="button" onClick={onDone}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" type="submit" loading={busy}>
          Save
        </Button>
      </div>
    </form>
  )
}
