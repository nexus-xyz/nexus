import { type ReactNode, useId, useLayoutEffect, useState } from 'react'
import { keepPreviousData, useQuery } from '@tanstack/react-query'
import type { Choice } from '@shared/nexus-kit/protocol/types'
import { modeWords, NEVER_ASKS, payWords } from '@/lib/agentWords'
import { cn } from '@/lib/cn'
import { plainError } from '@/lib/errorWords'
import { agentName, modelName } from '@/lib/format'
import type { OverlayProps } from '@/models/registry'
import { promptOf, updateSchedule, useSchedules } from '@/models/schedules'
import { useLists } from '@/models/sessions'
import { askStart } from '@/models/sessions/place'
import { unanswered } from '@/services/unanswered'
import { Button, Checkbox, Chevron, Collapse, FieldLabel, Input, Segmented, Select, Sheet, Skeleton, Textarea } from '@/ui'
import { type Draft, draftOf, requestOf, type Unit } from './draft'
import { DAYS, OVERLAPS } from './words'

/** Changes a schedule. A new one is made by talking (features/home, NewSchedule), and all of it can be changed here. */
export function ScheduleForm({ schedule: id, close }: OverlayProps<'schedule'>) {
  const schedule = useSchedules((s) => s.list.find((one) => one.id === id))
  const projects = useLists((s) => s.projects)
  const local = projects.filter(({ server }) => server === 'local')
  const prompt = useQuery({ queryKey: ['schedule', id, 'edit'], queryFn: () => promptOf(id), staleTime: 0, gcTime: 0 })
  if (!schedule || prompt.data === undefined)
    return (
      <Sheet open onOpenChange={(open) => !open && close()} title="Edit schedule">
        {prompt.isError || !schedule ? <p className="text-sm text-destructive">{schedule ? prompt.error?.message : 'This schedule was deleted.'}</p> : <Skeleton width="60%" />}
      </Sheet>
    )
  return <Fields start={draftOf(schedule, prompt.data)} id={id} projects={local.map(({ id, name }) => ({ value: id, label: name }))} close={close} />
}

const USUAL = '-'

function Fields({ start, id, projects, close }: { start: Draft; id: string; projects: { value: string; label: string }[]; close(): void }) {
  const [draft, setDraft] = useState(start)
  const [more, setMore] = useState(false)
  const form = useId()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<{ field?: keyof Draft; message: string }>()
  const warning = useId()
  const invalid = (field: keyof Draft): Invalid => error?.field === field ? { 'aria-invalid': true, 'aria-describedby': warning } : {}
  useLayoutEffect(() => {
    if (!error?.field) return
    const bad = document.getElementById(form)?.querySelector<HTMLElement>('[aria-invalid="true"]')
    if (!bad) return
    const control = bad.querySelector('button') ?? bad
    control.focus()
    // The limit can still be unfolding when the browser first scrolls to it.
    const fold = control.closest('.collapse-box')
    if (fold) void Promise.allSettled(fold.getAnimations().map((motion) => motion.finished)).then(() => {
      if (document.activeElement === control) control.scrollIntoView({ block: 'nearest' })
    })
  }, [error, form])
  const set = (change: Partial<Draft>) => {
    setDraft((was) => ({ ...was, ...change }))
    setError(undefined)
  }
  const { project, agent, provider, model } = draft
  const offer = useQuery({
    queryKey: ['schedule-start', project, agent, provider, model],
    enabled: !!project,
    placeholderData: keepPreviousData,
    queryFn: () => askStart('local', { project, text: '', where: { kind: 'local' }, ...(agent && { agent }), ...(provider && { provider }), ...(model && { model }) }),
  })
  const choices = offer.data?.choices
  const first = offer.data?.start
  const agentNow = agent ?? first?.agent.value ?? ''
  const providerNow = provider ?? first?.provider.value ?? ''
  // Nobody watches a run, so what never asks is only ever the person's own pick here.
  const usual = first?.mode.value === NEVER_ASKS ? (choices?.mode.some(({ value }) => value === 'auto') ? 'auto' : 'default') : first?.mode.value
  const modeNow = draft.mode ?? usual ?? ''
  const submit = async () => {
    const request = requestOf({ ...draft, agent: agentNow || undefined, provider: providerNow || undefined, mode: modeNow || undefined })
    if ('field' in request) {
      if (request.field === 'runsPerDay' || request.field === 'timeout') setMore(true)
      return setError(request)
    }
    setSaving(true)
    try {
      await updateSchedule(id, request)
      close()
    } catch (failure) {
      setError({ message: unanswered(failure) ? 'No reply from Nexus yet, so it may have been saved. Check the list before you save it again.' : plainError(failure instanceof Error ? failure.message : String(failure)).words })
      setSaving(false)
    }
  }
  return (
    <Sheet
      open
      onOpenChange={(open) => !open && !saving && close()}
      title="Edit schedule"
      footer={
        <>
          {error && (
            <p id={warning} role="alert" className="mr-auto min-w-0 self-center text-sm text-destructive">
              {error.message}
            </p>
          )}
          <Button disabled={saving} onClick={close}>
            Cancel
          </Button>
          <Button type="submit" form={form} variant="primary" loading={saving}>
            Save
          </Button>
        </>
      }
    >
      <form id={form} className="flex flex-col gap-5" onSubmit={(event) => {
        event.preventDefault()
        if (!saving) void submit()
      }}>
        <FieldLabel label="Message" hint="Each run starts a new session with this message. The agent sees only this message and the project.">
          <Textarea {...invalid('prompt')} data-autofocus value={draft.prompt} placeholder="Review yesterday's changes and list what looks risky" onChange={(e) => set({ prompt: e.target.value })} className="min-h-28" />
        </FieldLabel>
        <FieldLabel label="Name">
          <Input value={draft.title} placeholder="The first line of the message" onChange={(e) => set({ title: e.target.value })} />
        </FieldLabel>
        <Field label="Project" {...invalid('project')}>
          {/* Another project has its own models and its own usual choices. */}
          <Select className="w-full" label="Project" value={project} onValueChange={(next) => set({ project: next, model: undefined, effort: undefined, repo: '' })} options={projects.some(({ value }) => value === project) || !project ? projects : [{ value: project, label: 'Closed project' }, ...projects]} />
        </Field>
        <Times draft={draft} set={set} invalid={invalid} />
        {offer.isError && (
          <div role="alert" className="flex items-center gap-2">
            <p className="flex-1 text-sm text-destructive">Couldn&apos;t load the agent choices. {plainError(offer.error.message).words}</p>
            <Button size="sm" loading={offer.isFetching} onClick={() => void offer.refetch()}>
              Try again
            </Button>
          </div>
        )}
        <Field label="Agent">
          <Select className="w-full" label="Agent" value={agentNow} onValueChange={(next) => set({ agent: next, model: undefined, effort: undefined, provider: undefined, mode: undefined })} options={named(choices?.agent, agentNow, agentName)} />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Model">
            <Select className="w-full" label="Model" value={model ?? USUAL} onValueChange={(next) => set({ model: next === USUAL ? undefined : next, effort: undefined })} options={[{ value: USUAL, label: 'Default model' }, ...named(choices?.model, model, modelName)]} />
          </Field>
          {!!choices?.effort.length && (
            <Field label="Effort">
              <Select className="w-full" label="Effort" value={draft.effort ?? USUAL} onValueChange={(next) => set({ effort: next === USUAL ? undefined : next })} options={[{ value: USUAL, label: 'Default' }, ...named(choices.effort, draft.effort)]} />
            </Field>
          )}
        </div>
        <Field label="Permissions">
          <Select className="w-full" label="Permissions" value={modeNow} onValueChange={(mode) => set({ mode })} options={named(choices?.mode, modeNow).map(({ value }) => ({ value, label: modeWords(value) }))} />
          {modeNow === NEVER_ASKS ? (
            <p role="alert" className="text-xs text-warning">
              Each run can change any file and run any command, with nobody watching.
            </p>
          ) : (
            modeNow === 'default' && <p className="text-xs text-muted-foreground">A run waits for you each time it needs permission.</p>
          )}
        </Field>
        {/* A server that lists nobody lets the agent's usual one pay. */}
        {(!!choices?.provider.length || !!providerNow) && (
          <Field label="Billing">
            <Select className="w-full" label="Billing" value={providerNow} onValueChange={(next) => set({ provider: next, model: undefined, effort: undefined })} options={named(choices?.provider, providerNow).map(({ value }) => ({ value, label: payWords(value, agentNow) }))} />
          </Field>
        )}
        <div>
          <Button variant="ghost" size="sm" aria-expanded={more} className="-ml-2 text-muted-foreground hover:text-foreground" onClick={() => setMore(!more)}>
            More options
            <Chevron open={more} />
          </Button>
          <Collapse open={more} className="flex flex-col gap-5 p-px pt-3">
            <Check label="New worktree for each run" on={draft.worktree} onPick={(worktree) => set({ worktree })} />
            {draft.worktree && (
              <FieldLabel label="Repository" hint="Only for a project that holds several repositories: the folder of the one to use.">
                <Input value={draft.repo} onChange={(e) => set({ repo: e.target.value })} />
              </FieldLabel>
            )}
            <Check label="Run late if missed" on={draft.catchUp} onPick={(catchUp) => set({ catchUp })} />
            <Field label="If a run is still in progress">
              <Select className="w-full" label="If a run is still in progress" value={draft.overlap} onValueChange={(overlap) => set({ overlap })} options={OVERLAPS} />
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <FieldLabel label="Maximum runs per day">
                <Input {...invalid('runsPerDay')} inputMode="numeric" value={draft.runsPerDay} onChange={(e) => set({ runsPerDay: e.target.value })} />
              </FieldLabel>
              <FieldLabel label="Stop after (minutes)">
                <Input {...invalid('timeout')} inputMode="numeric" placeholder="No limit" value={draft.timeout} onChange={(e) => set({ timeout: e.target.value })} />
              </FieldLabel>
            </div>
          </Collapse>
        </div>
      </form>
    </Sheet>
  )
}

/** The choices, with the value of now when the server does not list it any more. */
const named = (choices: readonly Choice[] | undefined, now?: string, label = (value: string) => value) => {
  const all = (choices ?? []).map(({ value, name }) => ({ value, label: name }))
  return now && !all.some(({ value }) => value === now) ? [{ value: now, label: label(now) }, ...all] : all
}

type Invalid = { 'aria-invalid'?: boolean; 'aria-describedby'?: string }

const Field = ({ label, children, ...props }: { label: string; children: ReactNode } & Invalid) => (
  <div {...props} role="group" aria-label={label} className="flex min-w-0 flex-col gap-1.5">
    <span className="text-sm font-medium text-foreground">{label}</span>
    {children}
  </div>
)
const Check = ({ label, on, onPick }: { label: string; on: boolean; onPick(on: boolean): void }) => (
  <label className="flex min-h-7 items-center gap-2 text-sm">
    <Checkbox checked={on} onCheckedChange={onPick} label={label} />
    <span>{label}</span>
  </label>
)

function Times({ draft, set, invalid }: { draft: Draft; set(change: Partial<Draft>): void; invalid(field: keyof Draft): Invalid }) {
  return (
    <Field label="When">
      <Segmented
        className="self-start"
        label="When"
        value={draft.kind}
        onValueChange={(kind) => set({ kind })}
        options={[
          { value: 'weekly', label: 'On days' },
          { value: 'interval', label: 'Every' },
          { value: 'manual', label: 'Manually' },
        ]}
      />
      {draft.kind === 'weekly' && (
        <>
          <div role="group" aria-label="Days" {...invalid('days')} className="flex items-center gap-1 pt-1">
            {DAYS.map((name, day) => {
              const on = draft.days.includes(day)
              return (
                <button
                  key={name}
                  type="button"
                  aria-label={name}
                  aria-pressed={on}
                  onClick={() => set({ days: on ? draft.days.filter((one) => one !== day) : [...draft.days, day] })}
                  className={cn('transition-state focus-ring h-7 flex-1 rounded-control text-xs font-medium', on ? 'bg-primary text-primary-foreground' : 'text-muted-foreground ring-1 ring-ring-control ring-inset hover:bg-hover')}
                >
                  {name.slice(0, 3)}
                </button>
              )
            })}
          </div>
          <label className="flex items-center gap-2 pt-1 text-sm">
            At
            <Input {...invalid('at')} aria-label="Time" className="w-20!" value={draft.at} placeholder="09:00" onChange={(e) => set({ at: e.target.value })} />
            <span className="text-xs text-muted-foreground">on this computer's clock</span>
          </label>
        </>
      )}
      {draft.kind === 'interval' && (
        <div className="flex items-center gap-2 pt-1">
          <Input {...invalid('every')} aria-label="How many" inputMode="numeric" className="w-20!" value={draft.every} onChange={(e) => set({ every: e.target.value })} />
          <Select label="Unit" value={draft.unit} onValueChange={(unit: Unit) => set({ unit })} options={(['minutes', 'hours', 'days'] as const).map((value) => ({ value, label: value }))} />
        </div>
      )}
      {draft.kind === 'manual' && <p className="pt-1 text-xs text-muted-foreground">It runs when you press Run now, or when its webhook is called.</p>}
    </Field>
  )
}
