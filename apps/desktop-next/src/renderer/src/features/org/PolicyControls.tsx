import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, FormRow, Loaded, Row, Section, useSave } from '@/features/settings'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Input, Select, Switch } from '@/ui'
import type { Control, ControlKind, ControlLevel, Model } from '@shared/rest/policy'
import { timeLeft } from './policyWords'

const KINDS: { value: ControlKind; label: string; note: string; tag: string }[] = [
  { value: 'pause', label: 'Pause', note: 'Blocks all model requests until it ends.', tag: 'Paused' },
  { value: 'limit', label: 'Limit', note: 'Allows only the models you pick until it ends.', tag: 'Limited' },
  { value: 'override', label: 'Override', note: 'Allows the models you pick until it ends, even if a policy blocks them.', tag: 'Override' },
]
const LEVELS: { value: ControlLevel; label: string }[] = [
  { value: 'organization', label: 'Organization' },
  { value: 'team', label: 'Team' },
  { value: 'person', label: 'Person' },
  { value: 'key', label: 'Key' },
]
const ENDS = [
  { value: '3600', label: 'In 1 hour' },
  { value: '86400', label: 'In 24 hours' },
  { value: '604800', label: 'In 7 days' },
  { value: 'at', label: 'Custom time…' },
]

/** Temporary pauses, limits and overrides. `team` is the team whose page this is. */
export function Controls({ team, canSet, canOverride, models }: { team?: string; canSet: boolean; canOverride: boolean; models: Model[] }) {
  const controls = useQuery({ queryKey: ['policy', 'controls', team ?? ''], queryFn: () => call('policy.controls', { team: canSet ? team : undefined }) })
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false, enabled: canSet })
  const teams = useQuery({ queryKey: ['teams', 'tree'], queryFn: () => call('teams.tree'), retry: false })
  const client = useQueryClient()
  const [adding, setAdding] = useState(false)
  const nameOf = (id: string) => members.data?.find((m) => m.userId === id)?.name ?? teams.data?.find((t) => t.slug === id)?.name ?? id
  const who = (c: Control) => (c.level === 'organization' ? 'The whole organization' : `${LEVELS.find((l) => l.value === c.level)?.label ?? ''} ${nameOf(c.subject)}`)
  const end = (c: Control) =>
    confirm({
      title: 'End this control now?',
      action: 'End control',
      danger: true,
      run: async () => {
        await call('policy.endControl', { team, id: c.id })
        notify('The control has ended.', { tone: 'success' })
        await client.invalidateQueries({ queryKey: ['policy'] })
      },
    })
  return (
    <Section
      title="Temporary controls"
      anchor="controls"
      action={
        canSet && !adding ? (
          <Button size="sm" onClick={() => setAdding(true)}>
            Add control
          </Button>
        ) : undefined
      }
    >
      <Loaded query={controls} what="the controls">
        {(all) => (
          <>
            {all.map((c) => (
              <Row key={c.id} label={who(c)} hint={[c.reason, c.models.length ? `${c.kind === 'limit' ? 'Only' : 'Allowed'} ${c.models.join(', ')}` : '', [c.createdBy && `Set by ${nameOf(c.createdBy)}`, timeLeft(c.expiresAt, Date.now())].filter(Boolean).join(', ')].filter(Boolean).join(' · ')}>
                <Badge tone="warning">{KINDS.find((k) => k.value === c.kind)?.tag ?? c.kind}</Badge>
                {canSet && (
                  <Button size="sm" onClick={() => end(c)}>
                    End now
                  </Button>
                )}
              </Row>
            ))}
            {all.length === 0 && <Row label={team ? 'No temporary controls on this team or its child teams.' : 'No temporary controls.'} />}
          </>
        )}
      </Loaded>
      {adding && <Form team={team} canOverride={canOverride} models={models} members={(members.data ?? []).map((m) => ({ value: m.userId, label: m.name || m.email }))} teams={(teams.data ?? []).map((t) => ({ value: t.slug, label: t.name }))} close={() => setAdding(false)} />}
    </Section>
  )
}

type Choice = { value: string; label: string }

function Form({ team, canOverride, models, members, teams, close }: { team?: string; canOverride: boolean; models: Model[]; members: Choice[]; teams: Choice[]; close(): void }) {
  const save = useSave(['policy'])
  const [kind, setKind] = useState<ControlKind>('pause')
  const [level, setLevel] = useState<ControlLevel>(team ? 'team' : 'organization')
  const [subject, setSubject] = useState(team ?? '')
  const [picked, setPicked] = useState<string[]>([])
  const [ends, setEnds] = useState('86400')
  const [at, setAt] = useState('')
  const [reason, setReason] = useState('')
  const [invalid, setInvalid] = useState('')
  const kinds = KINDS.filter((k) => canOverride || k.value !== 'override')
  const note = KINDS.find((k) => k.value === kind)!.note

  const send = () => {
    const end = ends === 'at' ? Date.parse(at) : Date.now() + Number(ends) * 1000
    const wrong =
      level !== 'organization' && !subject.trim()
        ? 'Pick who it applies to.'
        : !(end > Date.now())
          ? 'Pick an end time in the future.'
          : !reason.trim()
            ? 'Give a reason. The people it affects can see it.'
            : kind !== 'pause' && !picked.length
              ? 'Pick at least one model.'
              : ''
    setInvalid(wrong)
    if (wrong) return
    const control = { kind, level, reason: reason.trim(), expiresAt: new Date(end).toISOString(), ...(level !== 'organization' && { subject: subject.trim() }), ...(kind !== 'pause' && { models: picked }) }
    const run = () => call('policy.addControl', { team, control })
    // A pause stops requests at once: ask first.
    if (kind === 'pause') {
      const name = (choices: Choice[]) => choices.find((one) => one.value === subject)?.label || subject.trim()
      const who = level === 'organization' ? 'the whole organization' : level === 'team' ? `team ${name(teams)}` : level === 'person' ? name(members) : `key ${subject.trim()}`
      confirm({
        title: 'Pause now?',
        body: `Blocks all model requests for ${who} until ${new Date(end).toLocaleString()}.`,
        action: 'Pause now',
        danger: true,
        run: () => run().then(close),
      })
    } else void save.save(run).then((ok) => ok && close())
  }

  return (
    <form
      className="divide-y divide-border"
      onSubmit={(event) => {
        event.preventDefault()
        if (!save.busy) send()
      }}
    >
      <Row label="Control" hint={note}>
        <Select label="Control" value={kind} onValueChange={(v) => setKind(v as ControlKind)} options={kinds} />
      </Row>
      <Row label="Applies to">
        <Select
          label="Applies to"
          value={level}
          onValueChange={(v) => {
            setLevel(v as ControlLevel)
            setSubject(v === 'team' ? (team ?? '') : '')
          }}
          options={LEVELS.filter((l) => !team || l.value !== 'organization')}
        />
        {level === 'person' && <Select label="Person" value={subject || undefined} placeholder="Choose a person" onValueChange={setSubject} options={members} />}
        {level === 'team' && !team && <Select label="Team" value={subject || undefined} placeholder="Choose a team" onValueChange={setSubject} options={teams} />}
        {level === 'key' && <Input aria-label="Key id" placeholder="Key id" value={subject} onChange={(e) => setSubject(e.target.value)} />}
      </Row>
      {kind !== 'pause' &&
        models.map((m) => (
          <Row key={m.id} label={m.name} hint={m.id}>
            <Switch label={`${kind === 'limit' ? 'Allow only' : 'Allow'} ${m.name}`} checked={picked.includes(m.id)} onCheckedChange={(on) => setPicked(on ? [...picked, m.id] : picked.filter((id) => id !== m.id))} />
          </Row>
        ))}
      <Row label="Ends">
        <Select label="Ends" value={ends} onValueChange={setEnds} options={ENDS} />
        {ends === 'at' && <Input type="datetime-local" aria-label="End time" value={at} onChange={(e) => setAt(e.target.value)} />}
      </Row>
      <FormRow label="Reason" hint="The people it affects can see this.">
        {(id) => <Input id={id} value={reason} onChange={(e) => setReason(e.target.value)} />}
      </FormRow>
      <div className="flex flex-wrap items-center justify-end gap-3 py-3">
        <span role="alert" className="text-sm text-destructive">
          {invalid}
        </span>
        {save.status}
        <Button variant="ghost" onClick={close}>
          Cancel
        </Button>
        <Button type="submit" variant="primary" loading={save.busy}>
          {KINDS.find((k) => k.value === kind)!.label}
        </Button>
      </div>
    </form>
  )
}
