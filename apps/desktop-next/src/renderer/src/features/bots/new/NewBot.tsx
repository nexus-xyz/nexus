import { type ReactNode, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Plus, X } from 'lucide-react'
import type { Bot, NewBot, Trust } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { cn } from '@/lib/cn'
import { Button, Dialog, Icon, IconButton, Input, Segmented, Select, Textarea } from '@/ui'
import { keep, startBots, useAdmin, useBots } from '../api'
import { Facet } from '../Facet'
import { AddMenu, KIND_ICONS } from '../KindMenu'
import { BotModel, BotPays } from '../page/BotChips'
import { useFirstPays, usePays } from '../page/pay'
import { useRepos } from '../page/triggers'
import { BOT_AGENTS, NAME_MAX, refusalLine } from '../rules/bots'
import { draftFix, type Field, type Fix, ownerHelp } from '../rules/draft'
import { LOOKS, lookOf, type Look, nextUnused } from '../rules/facet'
import { RUNS_PER_HOUR } from '../rules/schedule'
import { type AddKind, draftTitle, requestsOf, type TriggerDraft } from '../rules/triggers'
import { TriggerForm } from '../TriggerForm'
import { ProjectPicker, useBotProjects } from '../ProjectPicker'
import { raiseAsks } from '../rules/trust'
import { TrustPicker } from '../TrustPicker'

type Refusal = { status?: number; code?: string | null; message: string }

/** A bot: its name, its one job, what wakes it, where it works and whose it is. */
export function NewBotDialog({ close }: { close(): void }) {
  const { personal, orgName } = useAccess()
  const admin = useAdmin()
  const bots = useBots().data ?? []
  const person = useQuery({ queryKey: ['me'], queryFn: () => call('me.get') }).data?.userName ?? ''
  const projects = useBotProjects()
  const [name, setName] = useState('')
  const [job, setJob] = useState('')
  const [look, setLook] = useState<Look>()
  const [picked, setPicked] = useState<string[]>()
  const [company, setCompany] = useState(false)
  const [audience, setAudience] = useState<'projects' | 'private'>('projects')
  const [runs, setRuns] = useState<Pick<Bot, 'agent' | 'model' | 'effort' | 'fast' | 'pays'>>({ agent: BOT_AGENTS[0].key, fast: false })
  const [trust, setTrust] = useState<Trust>()
  const [asked, setAsked] = useState<string>()
  const [triggers, setTriggers] = useState<TriggerDraft[]>([])
  const [form, setForm] = useState<{ start: AddKind | TriggerDraft; at?: number }>()
  const [fix, setFix] = useState<Fix>()
  const [refusal, setRefusal] = useState<string>()
  const [creating, setCreating] = useState(false)

  // Until the person picks: the first look that no bot of theirs has, and the first project.
  const shown = look ?? nextUnused(bots.map(lookOf))
  const works = picked ?? projects.slice(0, 1).map(({ id }) => id)
  const owner = company && admin ? 'company' : 'person'
  const usual = useFirstPays(runs.agent)
  const bot = { ...runs, pays: runs.pays ?? usual, owner, runsOn: 'cloud', projects: works } as const
  const pays = usePays(bot)
  const from = works.length ? works : projects.map(({ id }) => id)
  const repos = useRepos(from)
  const errorUnder = (field: Field) =>
    fix?.field === field && (
      <p role="alert" className="text-sm text-destructive">
        {fix.words}
      </p>
    )

  const create = async () => {
    const draft: NewBot = { name: name.trim(), job: job.trim(), owner, agent: runs.agent, avatar: shown, model: runs.model, effort: runs.effort, fast: runs.fast, pays: pays?.payer === 'plan' ? 'plan' : 'credits', projects: works, audience, trust }
    const wrong = draftFix(
      draft,
      bots.map((one) => one.name),
    )
    setFix(wrong)
    setRefusal(undefined)
    if (wrong || creating) return
    // Asked once: the second press is the yes.
    const question = raiseAsks(name, undefined, trust)
    if (question && question !== asked) return setAsked(question)
    setCreating(true)
    const same = samePerson()
    let made: Bot
    try {
      made = await call('bots.create', draft)
    } catch (error) {
      if (!same()) return
      setRefusal(refusalLine(error as Refusal, draft.agent, draft.model))
      setCreating(false)
      // The answer can be lost after the bot was made: the list says so, and its name is then taken.
      return void queryClient.invalidateQueries({ queryKey: ['bots'] })
    }
    if (!same()) return
    keep(made)
    if (made.pays === 'plan') startBots(true)
    try {
      for (const trigger of triggers) for (const request of requestsOf(trigger, repos)) await call('bots.addTrigger', { bot: made.id, trigger: request, key: crypto.randomUUID() })
    } catch (error) {
      if (same()) notify("A trigger wasn't saved", { tone: 'error', description: `The bot was created, but a trigger wasn't saved: ${(error as Error).message} Add it again from Overview.` })
    }
    if (!same()) return
    close()
    navigate('bot', { bot: made.id })
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !creating && close()}
      title="New bot"
      description="A bot does one job on its own. You have one chat with it, and it remembers what it learns."
      className="w-[min(620px,calc(100vw-32px))]"
      footer={
        <div className="flex min-w-0 flex-1 flex-col gap-2">
          {asked && (
            <p role="alert" className="text-sm font-medium text-foreground">
              {asked}
            </p>
          )}
          {refusal && (
            <p role="alert" className="text-sm text-destructive">
              {refusal}
            </p>
          )}
          <div className="flex min-w-0 items-center gap-1">
            <div className="-ml-2 flex min-w-0 flex-1 items-center gap-1">
              <BotModel bot={bot} onPick={({ model, effort, ...rest }) => setRuns((was) => ({ ...was, ...rest, ...(model !== undefined && { model: model ?? undefined }), ...(effort !== undefined && { effort: effort ?? undefined }) }))} />
              <BotPays bot={bot} title="Model and billing" onPick={(pays) => setRuns((was) => ({ ...was, pays }))} />
            </div>
            <Button disabled={creating} onClick={close}>
              Cancel
            </Button>
            <Button variant="primary" className="ml-1" loading={creating} onClick={() => void create()}>
              {creating ? 'Creating…' : asked ? 'Allow and create' : 'Create bot'}
            </Button>
          </div>
        </div>
      }
    >
      <div className="flex flex-wrap gap-x-4 gap-y-3">
        <Field label="Name" className="min-w-50 flex-1">
          <Input autoFocus aria-label="Name" placeholder="Bot name" maxLength={NAME_MAX} value={name} aria-invalid={fix?.field === 'name'} onChange={(event) => setName(event.target.value)} />
          {errorUnder('name')}
        </Field>
        <Field label="Icon">
          <div role="radiogroup" aria-label="Icon" className="flex gap-1.5">
            {LOOKS.map((one) => (
              <button
                key={one}
                type="button"
                role="radio"
                aria-checked={one === shown}
                aria-label={one}
                onClick={() => setLook(one)}
                className={cn('transition-state press flex size-8 items-center justify-center rounded-control text-foreground ring-inset hover:bg-hover', one === shown ? 'bg-selected ring-2 ring-foreground' : 'ring-1 ring-ring-control')}
              >
                <Facet look={one} size={24} />
              </button>
            ))}
          </div>
        </Field>
      </div>
      <Field label="Instructions" hint="Write them like a note to a new teammate. The bot reads them before every run.">
        <Textarea aria-label="Instructions" rows={4} placeholder="What should it do, and when should it tell you?" value={job} aria-invalid={fix?.field === 'job'} onChange={(event) => setJob(event.target.value)} />
        {errorUnder('job')}
      </Field>
      <Field label="Triggers" hint="You can also message the bot any time. Its own messages never trigger it.">
        {triggers.length > 0 && (
          <ul className="flex flex-col rounded-md ring-1 ring-ring-control ring-inset">
            {triggers.map((trigger, at) => (
              <li key={at} className="flex h-11 items-center gap-1 border-border pr-2 not-first:border-t">
                <button type="button" onClick={() => setForm({ start: trigger, at })} className="transition-state flex h-full min-w-0 flex-1 items-center gap-2.5 rounded-md pl-3 text-left hover:bg-hover">
                  <Icon icon={KIND_ICONS[trigger.kind]!} size={16} className="text-icon" />
                  <span className="shrink-0 text-sm font-medium">{draftTitle(trigger)}</span>
                  <span className="min-w-0 flex-1 truncate text-sm text-muted-foreground">{trigger.prompt}</span>
                </button>
                <IconButton icon={X} size="sm" tooltip={false} label={`Remove ${draftTitle(trigger)}`} onClick={() => setTriggers(triggers.filter((_, n) => n !== at))} />
              </li>
            ))}
          </ul>
        )}
        <AddMenu align="start" onPick={(start) => setForm({ start })}>
          <Button size="sm" icon={Plus} className="self-start">
            Add
          </Button>
        </AddMenu>
      </Field>
      {projects.length > 0 && (
        <Field label="Projects">
          <ProjectPicker picked={works} onChange={setPicked} />
        </Field>
      )}
      <Field label="Trust">
        <TrustPicker
          value={trust}
          unset="Your organization's limit"
          onChange={(next) => {
            setAsked(undefined)
            setTrust(next)
          }}
        />
      </Field>
      <div className="flex flex-wrap gap-x-4 gap-y-3">
        <Field label="Owner" className="min-w-50 flex-1" hint={ownerHelp({ org: personal ? '' : orgName, admin, company: owner === 'company', name, person, pays })}>
          {!personal && (
            <Segmented
              className="self-start"
              label="Owner"
              value={owner}
              onValueChange={(value) => setCompany(value === 'company')}
              options={[
                { value: 'person', label: 'You' },
                { value: 'company', label: orgName, disabled: !admin },
              ]}
            />
          )}
          {errorUnder('owner')}
        </Field>
        <Field label="Visibility" className="min-w-50 flex-1">
          <Select<'projects' | 'private'>
            className="w-full"
            label="Visibility"
            value={audience}
            onValueChange={setAudience}
            options={[
              { value: 'projects', label: 'Project members' },
              { value: 'private', label: 'Only me' },
            ]}
          />
        </Field>
      </div>
      {form && (
        <TriggerForm
          start={form.start}
          editing={form.at !== undefined}
          projects={from}
          cap={RUNS_PER_HOUR}
          close={() => setForm(undefined)}
          save={async (_, draft) => setTriggers(form.at === undefined ? [...triggers, draft] : triggers.map((one, at) => (at === form.at ? draft : one)))}
        />
      )}
    </Dialog>
  )
}

const Field = ({ label, hint, className, children }: { label: string; hint?: string; className?: string; children: ReactNode }) => (
  <div className={cn('flex min-w-0 flex-col gap-1.5', className)}>
    <span className="text-sm font-medium text-foreground">{label}</span>
    {children}
    {hint && <p className="text-xs text-pretty text-muted-foreground">{hint}</p>}
  </div>
)
