import { type ReactNode, useId, useState } from 'react'
import type { UseQueryResult } from '@tanstack/react-query'
import type { Named, TriggerRequest } from '@shared/rest/bots'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { plainError } from '@/lib/errorWords'
import { Button, Checkbox, FieldLabel, Icon, Input, Segmented, Select, Sheet, Textarea } from '@/ui'
import { KIND_ICONS } from './KindMenu'
import { useChannels, useRepos, useTeams } from './page/triggers'
import { DAYS, localZone, PARTS, wallOf } from './rules/cron'
import { EVERY, MODES, readingOf, type ScheduleDraft, switched } from './rules/schedule'
import { type AddKind, draftError, emptyDraft, GITHUB, KINDS, LINEAR, PROMPT_MAX, requestsOf, type TriggerDraft } from './rules/triggers'

interface Props {
  /** A new one of this kind, or one to change. */
  start: AddKind | TriggerDraft
  editing: boolean
  projects: readonly string[]
  cap: number
  close(): void
  /** It closes once this is done. A failure shows in it, and what was typed stays. */
  save(requests: TriggerRequest[]): Promise<unknown>
}

/** What wakes the bot, and what it does then. */
export function TriggerForm({ start, editing, projects, cap, close, save }: Props) {
  const form = useId()
  const [initial] = useState(() => (typeof start === 'string' ? emptyDraft(start) : start))
  const [draft, setDraft] = useState(initial)
  const dirty = JSON.stringify(draft) !== JSON.stringify(initial)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string>()
  const repos = useRepos(projects)
  const change = (next: TriggerDraft) => {
    setDraft(next)
    setError(undefined)
  }
  const submit = async () => {
    const why = draftError(draft, cap)
    if (why) return setError(why)
    setSaving(true)
    try {
      await save(requestsOf(draft, repos, cap))
      close()
    } catch (failure) {
      setError(plainError(failure instanceof Error ? failure.message : String(failure)).words)
      setSaving(false)
    }
  }
  return (
    <Sheet
      open
      onOpenChange={(open) => !open && !saving && close()}
      requireExplicitClose={dirty || saving}
      title={KINDS[draft.kind].label}
      mark={<Icon icon={KIND_ICONS[draft.kind]!} size={18} className="text-icon" />}
      footer={
        <>
          {error && (
            <p role="alert" className="mr-auto min-w-0 self-center text-sm text-destructive">
              {error}
            </p>
          )}
          <Button disabled={saving} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" loading={saving} type="submit" form={form}>
            {saving ? 'Saving…' : editing ? 'Save' : 'Add trigger'}
          </Button>
        </>
      }
    >
      <form
        id={form}
        className="flex flex-col gap-5"
        onSubmit={(event) => {
          event.preventDefault()
          if (!saving) void submit()
        }}
      >
        {draft.kind === 'schedule' && <Schedule draft={draft.schedule} cap={cap} onChange={(schedule) => change({ ...draft, schedule })} />}
        {draft.kind === 'github' && (
          <>
            <Field label="Event">
              <Select className="w-full" label="Event" value={draft.event} onValueChange={(event) => change({ ...draft, event })} options={Object.entries(GITHUB).map(([value, { label }]) => ({ value: value as keyof typeof GITHUB, label }))} />
            </Field>
            {GITHUB[draft.event].branch && (
              <FieldLabel label="Branch">
                <Input value={draft.branch} placeholder="Any branch" onChange={(event) => change({ ...draft, branch: event.target.value })} />
              </FieldLabel>
            )}
            <Field label="Repositories">
              <div className="flex flex-col gap-1">
                <Check label="All repositories in its projects" on={!draft.repos.length} onPick={() => change({ ...draft, repos: [] })} />
                {repos.map((repo) => (
                  <Check key={repo} label={repo} on={draft.repos.includes(repo)} onPick={(on) => change({ ...draft, repos: on ? [...draft.repos, repo] : draft.repos.filter((one) => one !== repo) })} />
                ))}
              </div>
            </Field>
          </>
        )}
        {draft.kind === 'slack' && <Slack draft={draft} onChange={change} />}
        {draft.kind === 'linear' && <Linear draft={draft} onChange={change} />}
        <FieldLabel label="Trigger instructions">
          <Textarea value={draft.prompt} maxLength={PROMPT_MAX} placeholder="What should the bot do when this happens?" onChange={(event) => change({ ...draft, prompt: event.target.value })} />
        </FieldLabel>
      </form>
    </Sheet>
  )
}

const Field = ({ label, children }: { label: string; children: ReactNode }) => (
  <div role="group" aria-label={label} className="flex flex-col gap-1.5">
    <span className="text-sm font-medium text-foreground">{label}</span>
    {children}
  </div>
)
const Check = ({ label, on, onPick }: { label: string; on: boolean; onPick(on: boolean): void }) => (
  <label className="flex min-h-7 items-center gap-2 text-sm">
    <Checkbox checked={on} onCheckedChange={onPick} label={label} />
    <span className="min-w-0 truncate">{label}</span>
  </label>
)

/** A list that a connector of Nexus reads: while it is read, when it is empty, and when it cannot be. */
function Seen({ query, what, value, any, onPick }: { query: UseQueryResult<Named[]>; what: 'channel' | 'team'; value: string; any?: string; onPick(one: Named): void }) {
  const from = what === 'channel' ? 'Slack' : 'Linear'
  if (query.isPending) return <p role="status" className="text-sm text-muted-foreground">Loading the {from} {what}s…</p>
  if (query.isError)
    return (
      <div className="flex items-center gap-2 text-sm">
        <p role="alert" className="min-w-0 flex-1 text-destructive">
          Couldn&apos;t load the {from} {what}s. {plainError(query.error.message).words}
        </p>
        <Button size="sm" onClick={() => void query.refetch()}>
          Try again
        </Button>
      </div>
    )
  if (!query.data.length && !any) return <p className="text-sm text-muted-foreground">Nexus&apos;s {from} connector can&apos;t see any {what}s.</p>
  const ALL = '-'
  return (
    <Select
      className="w-full"
      label={what === 'channel' ? 'Channel' : 'Team'}
      placeholder={`Pick a ${what}`}
      value={value || (any ? ALL : undefined)}
      onValueChange={(id) => onPick(query.data.find((one) => one.id === id) ?? { id: '', name: '' })}
      options={[...(any ? [{ value: ALL, label: any }] : []), ...query.data.map(({ id, name }) => ({ value: id, label: what === 'channel' ? `#${name}` : name }))]}
    />
  )
}

function Slack({ draft, onChange }: { draft: Extract<TriggerDraft, { kind: 'slack' }>; onChange(draft: TriggerDraft): void }) {
  const channels = useChannels(true)
  return (
    <>
      <Field label="Channel">
        <Seen query={channels} what="channel" value={draft.channel} onPick={({ id, name }) => onChange({ ...draft, channel: id, name })} />
      </Field>
      <Field label="Messages">
        <Segmented
          className="self-start"
          label="Messages"
          value={draft.mentions ? 'mention' : 'any'}
          onValueChange={(value) => onChange({ ...draft, mentions: value === 'mention' })}
          options={[
            { value: 'any', label: 'Any message' },
            { value: 'mention', label: 'Only @-mentions' },
          ]}
        />
      </Field>
    </>
  )
}

function Linear({ draft, onChange }: { draft: Extract<TriggerDraft, { kind: 'linear' }>; onChange(draft: TriggerDraft): void }) {
  const teams = useTeams(true)
  return (
    <>
      <Field label="Event">
        <Select className="w-full" label="Event" value={draft.event} onValueChange={(event) => onChange({ ...draft, event })} options={Object.entries(LINEAR).map(([value, { label }]) => ({ value: value as keyof typeof LINEAR, label }))} />
      </Field>
      {LINEAR[draft.event].team && (
        <Field label="Team">
          <Seen query={teams} what="team" any="Every team" value={draft.team} onPick={({ id, name }) => onChange({ ...draft, team: id, name })} />
        </Field>
      )}
    </>
  )
}

const zones = () => {
  const here = localZone()
  return [here, 'UTC', ...Intl.supportedValuesOf('timeZone')].filter((zone, at, all) => all.indexOf(zone) === at)
}

function Schedule({ draft, cap, onChange }: { draft: ScheduleDraft; cap: number; onChange(draft: ScheduleDraft): void }) {
  const reading = readingOf(draft, cap, wallOf(now(), draft.timezone))
  const [all] = useState(zones)
  const parts = draft.cron.trim().split(/\s+/)
  const wrong = 'error' in reading ? reading.part : undefined
  return (
    <>
      <Segmented className="self-start" label="Repeat" value={draft.mode} onValueChange={(mode) => onChange(switched(draft, mode))} options={Object.entries(MODES).map(([value, label]) => ({ value: value as keyof typeof MODES, label }))} />
      <div role="status" className="rounded-control bg-well px-3 py-2.5">
        {'error' in reading ? (
          <p className="text-sm text-destructive">{reading.error}</p>
        ) : (
          <>
            <p className="text-sm font-medium">{reading.title}</p>
            {reading.next && <p className="pt-0.5 text-xs text-muted-foreground tabular-nums">{reading.next}</p>}
          </>
        )}
      </div>
      {draft.mode === 'hourly' && (
        <Field label="Every">
          <Select className="w-full" label="Every" value={String(draft.every)} onValueChange={(every) => onChange({ ...draft, every: Number(every) })} options={EVERY.map(([value, label]) => ({ value: String(value), label }))} />
        </Field>
      )}
      {draft.mode === 'days' && (
        <Field label="Days">
          <div className="flex flex-wrap gap-1">
            {/* The week starts on Monday here, as in the app's other calendars. */}
            {[1, 2, 3, 4, 5, 6, 0].map((day) => (
              <button
                key={day}
                type="button"
                aria-pressed={draft.days[day]}
                onClick={() => onChange({ ...draft, days: draft.days.map((on, at) => (at === day ? !on : on)) })}
                className={cn('transition-state press h-7 rounded-sm px-2.5 text-sm', draft.days[day] ? 'bg-primary text-primary-foreground' : 'text-muted-foreground ring-1 ring-ring-control ring-inset hover:bg-hover')}
              >
                {DAYS[day]}
              </button>
            ))}
          </div>
        </Field>
      )}
      {draft.mode === 'monthly' && (
        <FieldLabel label="Day of the month">
          <Input type="number" min={1} max={31} className="w-24!" value={draft.dayOfMonth} onChange={(event) => onChange({ ...draft, dayOfMonth: Number(event.target.value) })} />
        </FieldLabel>
      )}
      {(draft.mode === 'days' || draft.mode === 'monthly') && (
        <FieldLabel label="At">
          <Input className="w-24! tabular-nums" value={draft.at} placeholder="09:00" onChange={(event) => onChange({ ...draft, at: event.target.value })} />
        </FieldLabel>
      )}
      {draft.mode === 'cron' && (
        <FieldLabel label="Cron expression">
          <Input className="font-mono" value={draft.cron} aria-invalid={'error' in reading} spellCheck={false} onChange={(event) => onChange({ ...draft, cron: event.target.value })} />
          <span aria-hidden className="flex gap-3 text-xs">
            {PARTS.map((part, at) => (
              <span key={part} className={part === wrong ? 'text-destructive' : 'text-faint'}>
                <span className="font-mono text-secondary">{parts[at] ?? '–'}</span> {part}
              </span>
            ))}
          </span>
        </FieldLabel>
      )}
      <Field label="Time zone">
        <Select className="w-full" label="Time zone" value={draft.timezone} onValueChange={(timezone) => onChange({ ...draft, timezone })} options={(all.includes(draft.timezone) ? all : [draft.timezone, ...all]).map((zone) => ({ value: zone, label: zone.replaceAll('_', ' ') }))} />
      </Field>
    </>
  )
}
