import { useQuery } from '@tanstack/react-query'
import { Suspense, useState } from 'react'
import { OwnClouds } from '@/features/cloud-machines'
import { confirm, FormRow, Loaded, Note, Options, Row, SaveButton, Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Input, Select, Textarea } from '@/ui'
import type { OrgSettings, Placement } from '@shared/rest/org'

// What the organization's admins decide about every cloud machine: where it runs, when it sleeps and where it may connect.
// Each can cost money or lock people out, so a change asks first, and the page only ever shows what the server has.

const saved = () => void notify('Saved.', { tone: 'success' })
/** `failed`: the change was refused or lost. The dialog says so, and the page goes back to what the server has. */
const ask = (title: string, body: string, run: () => Promise<unknown>, failed?: () => void) =>
  confirm({ title, body, action: 'Save', run: () => run().then(saved, (error) => (failed?.(), Promise.reject(error))) })

export function CloudRules() {
  const access = useAccess()
  const admin = access.can('org.settings')
  const settings = useQuery({ queryKey: ['org'], queryFn: () => call('org.settings') })
  const placement = useQuery({ queryKey: ['org', 'placement'], queryFn: () => call('org.placement'), enabled: admin, retry: false })
  return (
    <>
      {access.known && !admin && <Note>Only organization admins can change this.</Note>}
      {admin && (
        <Loaded query={placement} what="where machines run">
          {(now) => now && <Where now={now} />}
        </Loaded>
      )}
      <Suspense>
        <OwnClouds scope="org" />
      </Suspense>
      <Loaded query={settings} what="the machine rules">
        {(s) => (
          <>
            {s.sleep && <Sleep key={s.sleep.minutes} sleep={s.sleep} lock={access.personal ? 'Personal accounts use 5 minutes.' : !admin} />}
            {s.network && <Network key={JSON.stringify(s.network.set)} set={s.network.set} lock={access.personal ? 'Personal accounts can’t change this.' : !admin} />}
            {!s.sleep && !s.network && !admin && <Note>This Nexus server has no machine rules to show.</Note>}
          </>
        )}
      </Loaded>
    </>
  )
}

const WHERE: { value: Placement['where']; label: string; done: string }[] = [
  { value: 'nexus_and_own', label: 'Nexus Cloud and your cloud', done: 'Sessions can run on Nexus Cloud or on your own cloud.' },
  { value: 'own_only', label: 'Your cloud only', done: 'Machines run only in your own cloud account, which pays for them.' },
  { value: 'nexus_only', label: 'Nexus Cloud only', done: 'Machines never run on your own cloud.' },
]

function Where({ now }: { now: Placement }) {
  const own = now.providers.map((one) => ({ value: one.id, label: one.name }))
  const starts = now.where === 'nexus_only' ? [] : now.where === 'own_only' ? own : [{ value: 'nexus', label: 'Nexus Cloud' }, ...own]
  const nameOf = (id: string) => starts.find((one) => one.value === id)?.label ?? id
  return (
    <Section title="Where machines run" anchor="placement" foot="Your own cloud account bills the machines that run there. Nexus doesn’t charge for them.">
      <Options
        label="Where machines run"
        value={now.where}
        options={WHERE.map(({ value, label }) => ({ value, label, lock: value === 'own_only' && !own.length ? 'Add a runner provider first.' : undefined }))}
        onPick={(where) => ask('Change where cloud machines run?', `${WHERE.find((one) => one.value === where)!.done} This is for everyone in the organization.`, () => call('org.setPlacement', { placement: where }))}
      />
      {starts.length > 1 && (
        <Row label="New sessions start on" anchor="starts">
          <Select label="New sessions start on" value={now.starts} options={starts} onValueChange={(id) => ask(`Start new cloud sessions on ${nameOf(id)}?`, 'This is for everyone in the organization.', () => call('org.setPlacement', { defaultProvider: id }))} />
        </Row>
      )}
    </Section>
  )
}

function Sleep({ sleep, lock }: { sleep: NonNullable<OrgSettings['sleep']>; lock: string | boolean }) {
  const [typed, setTyped] = useState(String(sleep.minutes))
  const valid = /^\d+$/.test(typed) && Number(typed) >= 5 && Number(typed) <= 240
  const save = (value: number | null) =>
    ask(
      `Sleep after ${value ?? sleep.usual} minutes?`,
      'A cloud machine sleeps when its agent has been idle this long. This is for everyone in the organization.',
      () => call('org.setSetting', { name: 'cloudIdleMinutes', value }),
      () => setTyped(String(sleep.minutes)),
    )
  return (
    <Section title="Sleep" anchor="idle">
      <form onSubmit={(event) => (event.preventDefault(), valid && Number(typed) !== sleep.minutes && save(Number(typed)))}>
        <Row label="Sleep after the agent stops" lock={lock} hint={valid ? 'The machine keeps its disk.' : <span role="alert" className="text-destructive">Enter 5 to 240 minutes.</span>}>
          <SaveButton type="submit" changed={typed !== String(sleep.minutes)} disabled={!valid} />
          {sleep.minutes !== sleep.usual && typed === String(sleep.minutes) && !lock && (
            <Button size="sm" variant="ghost" onClick={() => save(null)}>
              Use default ({sleep.usual})
            </Button>
          )}
          <div className="w-16">
            <Input inputMode="numeric" aria-label="Minutes before a cloud machine sleeps" aria-invalid={!valid} value={typed} onChange={(event) => setTyped(event.target.value)} />
          </div>
          <span className="text-sm text-muted-foreground">minutes</span>
        </Row>
      </form>
    </Section>
  )
}

type Mode = 'open' | 'allow'

function Network({ set, lock }: { set: NonNullable<OrgSettings['network']>['set']; lock: string | boolean }) {
  // An organization that never chose follows the server, which reads here as Open: nothing is written until one picks.
  const stored = { mode: (set?.mode ?? 'open') as Mode, hosts: set?.hosts.join('\n') ?? '' }
  const [draft, setDraft] = useState(stored)
  /** What was typed for a change that failed: the page shows the old list again, and this puts it back. */
  const [lost, setLost] = useState<typeof stored>()
  const hosts = draft.hosts.split(/\s+/).filter(Boolean)
  const changed = draft.mode !== stored.mode || (draft.mode === 'allow' && hosts.join('\n') !== stored.hosts)
  const save = () =>
    ask(
      'Change where cloud machines can connect?',
      draft.mode === 'allow' ? 'Machines that start from now on reach only the built-in hosts and the ones you list. This is for everyone in the organization.' : 'It applies to machines that start from now on, for everyone in the organization.',
      () => call('org.setSetting', { name: 'cloudEgress', value: { mode: draft.mode, hosts } }),
      () => {
        setLost(draft)
        setDraft(stored)
      },
    )
  return (
    <Section title="Outbound network" anchor="network" foot={draft.mode === 'allow' ? 'With your cloud only, machines can’t start with an allow list.' : 'A change applies to machines that start after it.'}>
      <Options<Mode>
          label="Outbound network"
          value={draft.mode}
          disabled={!!lock}
          options={[
            { value: 'open', label: 'Open', hint: 'No limit from your organization.' },
            { value: 'allow', label: 'Allow list', hint: 'Only the built-in hosts and the ones you list.' },
          ]}
          onPick={(mode) => setDraft({ ...draft, mode })}
        />
      {draft.mode === 'allow' && (
        <FormRow label="Allowed hosts" hint="One per line, such as registry.example.com or *.corp.example.">
          {(id) => <Textarea id={id} aria-label="Allowed hosts" rows={4} className="font-mono" disabled={!!lock} value={draft.hosts} onChange={(event) => setDraft({ ...draft, hosts: event.target.value })} />}
        </FormRow>
      )}
      {lock ? (
        typeof lock === 'string' && <p className="py-3 text-xs text-muted-foreground">{lock}</p>
      ) : (
        (changed || lost) && (
          <div className="flex flex-wrap items-center justify-end gap-2 py-2.5">
            {lost && !changed && (
              <>
                <span role="alert" className="mr-auto text-sm text-destructive">
                  Not saved. This is what is in use.
                </span>
                <Button size="sm" variant="ghost" onClick={() => (setDraft(lost), setLost(undefined))}>
                  Put back what you typed
                </Button>
              </>
            )}
            {changed && (
              <>
                <Button size="sm" variant="ghost" onClick={() => (setDraft(stored), setLost(undefined))}>
                  Cancel
                </Button>
                <Button size="sm" variant="primary" onClick={save}>
                  Save
                </Button>
              </>
            )}
          </div>
        )
      )}
    </Section>
  )
}
