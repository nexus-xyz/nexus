import { useQuery } from '@tanstack/react-query'
import { Plus, SquarePen, Trash2, Webhook } from 'lucide-react'
import { type FormEvent, useId, useState } from 'react'
import { confirm, FormRow, Loaded, Note, Row, Section } from '@/features/settings'
import { changeEngineSettings } from '@/models/engineSettings'
import { call } from '@/services/platform'
import { Button, Dialog, EmptyState, IconButton, Input, Select } from '@/ui'
import type { Hook } from '@shared/nexus-kit/protocol/types'
import { useDesktopData } from './data'
import { EngineSettings, useChange } from './EngineSettings'
import { SettingsFile } from './SettingsFile'
import { EVENTS, wrongTime } from './words'

const FOOT = "Hooks run on this computer, in the session's folder."
const OFF = <Note>Your organization turned hooks off, so these don&apos;t run.</Note>
const None = ({ add }: { add?(): void }) => (
  <EmptyState
    icon={Webhook}
    title="No hooks yet"
    description="A hook runs a command on this computer when something happens in a session, such as a finished turn, a merge or a failed check."
    action={
      add && (
        <Button size="sm" icon={Plus} onClick={add}>
          Add hook
        </Button>
      )
    }
  />
)
const Line = ({ hook, children }: { hook: { event: string; command: string; timeoutSecs?: number | null }; children?: React.ReactNode }) => (
  <Row label={EVENTS[hook.event] ?? hook.event} hint={<code className="selectable font-hint break-all">{hook.command}</code>}>
    <span className="text-xs text-muted-foreground">Up to {hook.timeoutSecs ?? 60} s</span>
    {children}
  </Row>
)

export const Hooks = () => (
  <EngineSettings what="your hooks" old={<ReadOnly />}>
    {({ hooks }) => <Mine hooks={hooks.hooks} locked={hooks.locked} />}
  </EngineSettings>
)

function Mine({ hooks, locked }: { hooks: Hook[]; locked: boolean }) {
  /** The one that is open. `new`: one more. */
  const [open, setOpen] = useState<Hook | 'new'>()
  const add = () => setOpen('new')
  const remove = (hook: Hook) =>
    confirm({
      title: 'Delete this hook?',
      body: `“${hook.command}” no longer runs. You can't undo this.`,
      action: 'Delete',
      danger: true,
      run: () => changeEngineSettings({ hooks: { kind: 'remove', hook: hook.id } }),
    })
  return (
    <>
      {locked && OFF}
      {hooks.length ? (
        <Section
          title="Your hooks"
          anchor="hooks"
          foot={FOOT}
          action={
            !locked && (
              <Button size="sm" icon={Plus} onClick={add}>
                Add hook
              </Button>
            )
          }
        >
          {hooks.map((hook) => (
            <Line key={hook.id} hook={hook}>
              {!locked && (
                <>
                  <IconButton icon={SquarePen} label="Edit hook" onClick={() => setOpen(hook)} />
                  <IconButton icon={Trash2} label="Delete hook" onClick={() => remove(hook)} />
                </>
              )}
            </Line>
          ))}
        </Section>
      ) : (
        <None {...(!locked && { add })} />
      )}
      {open && <Edit {...(open !== 'new' && { hook: open })} close={() => setOpen(undefined)} />}
    </>
  )
}

function Edit({ hook, close }: { hook?: Hook; close(): void }) {
  const form = useId()
  const save = useChange()
  const [event, setEvent] = useState<string>(hook?.event ?? 'turnFinished')
  const [command, setCommand] = useState(hook?.command ?? '')
  const [secs, setSecs] = useState(String(hook?.timeoutSecs ?? 60))
  const wrong = wrongTime(secs)
  const send = async (e: FormEvent) => {
    e.preventDefault()
    if (wrong || !command.trim() || save.busy) return
    const now = { event, command: command.trim(), timeoutSecs: Number(secs) }
    if (await save.change({ hooks: hook ? { kind: 'replace', hook: hook.id, ...now } : { kind: 'add', ...now } })) close()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !save.busy && close()}
      title={hook ? 'Edit hook' : 'Add hook'}
      cancel="Cancel"
      footer={
        <Button type="submit" form={form} variant="primary" loading={save.busy} disabled={!command.trim() || !!wrong}>
          {hook ? 'Save' : 'Add hook'}
        </Button>
      }
    >
      <form id={form} onSubmit={(e) => void send(e)}>
        <FormRow label="Event">{() => <Select label="Event" value={event} onValueChange={setEvent} options={Object.entries(EVENTS).map(([value, label]) => ({ value, label }))} className="w-full" />}</FormRow>
        <FormRow label="Command" hint="It runs as you, with your permissions.">
          {(id) => <Input id={id} autoFocus value={command} onChange={(e) => setCommand(e.target.value)} placeholder="npm test" spellCheck={false} className="font-hint" />}
        </FormRow>
        <FormRow label="Time limit in seconds" {...(wrong && { error: wrong })}>
          {(id) => <Input id={id} inputMode="numeric" value={secs} aria-invalid={!!wrong} onChange={(e) => setSecs(e.target.value)} className="w-24!" />}
        </FormRow>
        {save.error && (
          <p role="alert" className="text-sm text-destructive">
            Not saved. {save.error}
          </p>
        )}
      </form>
    </Dialog>
  )
}

/** With an engine that cannot change them: as the settings file has them. */
function ReadOnly() {
  const data = useDesktopData()
  const info = useQuery({ queryKey: ['app-info'], queryFn: () => call('app.info') })
  return (
    <Loaded query={data} what="your hooks">
      {({ hooks, settingsPath }) => (
        <>
          {info.data?.hooks === false && OFF}
          {hooks.length ? (
            <Section anchor="hooks" foot={FOOT}>
              {hooks.map((hook, i) => (
                <Line key={i} hook={hook} />
              ))}
            </Section>
          ) : (
            <None />
          )}
          <SettingsFile path={settingsPath} />
        </>
      )}
    </Loaded>
  )
}
