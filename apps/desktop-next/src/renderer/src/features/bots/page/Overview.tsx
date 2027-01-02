import { type ReactNode, useEffect, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { CircleX, Ellipsis, Pencil, Plus, Trash2, Zap } from 'lucide-react'
import type { Bot, Trigger } from '@shared/rest/bots'
import { confirm } from '@/features/settings'
import { useOverlay } from '@/models/overlay'
import { effortWord } from '@/features/model-picker'
import { modelName } from '@/lib/format'
import { useProject } from '@/models/sessions'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { useTick } from '@/lib/useTick'
import { Button, Icon, IconButton, Loaded, Menu, MenuContent, MenuItem, MenuTrigger, Skeleton, Switch } from '@/ui'
import { useAdmin } from '../api'
import { AddMenu, KIND_ICONS } from '../KindMenu'
import { TriggerForm } from '../TriggerForm'
import { canChange } from '../rules/bots'
import { type AddKind, capOf, draftOf, groupsOf, type Known, MISSED_RUNS, neverLine, nextOf, reposOf, requestOf, titleOf, type TriggerDraft, writesOf, zoneOf } from '../rules/triggers'
import { RunsOnPicker } from '../RunsOnPicker'
import { BotModel, BotPays } from './BotChips'
import { EditBot } from './EditBot'
import { changeBot, usePays } from './pay'
import { triggersChanged, triggersQuery, upgrade, useKnown, write } from './triggers'

/** The bot's job, what it runs on, and what wakes it. */
export function Overview({ bot }: { bot: Bot }) {
  const admin = useAdmin()
  const mine = canChange(bot, admin)
  const pays = usePays(bot)
  const local = bot.runsOn === 'local'
  const query = useQuery(triggersQuery(bot.id))
  const triggers = query.data
  const known = useKnown(bot.projects, triggers ?? [])
  const [form, setForm] = useState<{ start: AddKind | TriggerDraft; group: Trigger[] }>()
  const [editing, setEditing] = useState(false)
  useTick(60_000)
  useEffect(() => {
    if (mine && triggers) void upgrade(bot.id, triggers)
  }, [mine, bot.id, triggers])
  return (
    <div className="scroll-y min-h-0 flex-1">
      <div className="mx-auto flex max-w-167 flex-col gap-8 px-6 pt-8 pb-16">
        <Part
          title="Instructions"
          action={
            mine && (
              <Button size="sm" variant="ghost" icon={Pencil} onClick={() => setEditing(true)}>
                Edit
              </Button>
            )
          }
        >
          <p className="selectable text-base text-pretty break-words whitespace-pre-wrap text-foreground">{bot.job || 'No instructions yet.'}</p>
          {bot.projects.length > 0 && (
            <p className="text-sm text-muted-foreground">
              Projects:{' '}
              {bot.projects.map((id, at) => (
                <span key={id}>
                  {at > 0 && ', '}
                  <ProjectName id={id} />
                </span>
              ))}
            </p>
          )}
        </Part>
        {(pays || local) && (
          <Part title="Model and billing">
            {mine ? (
              <div className="-ml-2 flex flex-wrap items-center gap-1">
                <BotModel bot={bot} onPick={(change) => void changeBot(bot, change, pays?.budget)} />
                <BotPays bot={bot} title="Billing" onPick={(payer) => void changeBot(bot, { pays: payer }, pays?.budget)} />
                {/* A bot on its owner's runner moves to this computer through the cloud: the server refuses it straight. */}
                {!bot.nexus && bot.runsOn !== 'byoc' && <RunsOnPicker owner={bot.owner} value={local ? 'local' : 'cloud'} onChange={(runsOn) => void changeBot(bot, { runsOn }, pays?.budget)} />}
              </div>
            ) : (
              <div className="text-sm text-secondary">
                <p>{[bot.model ? modelName(bot.model) : 'Auto', effortWord(undefined, bot.effort), bot.fast && 'Fast mode'].filter(Boolean).join(' · ')}</p>
                {pays && <p>Billed to: {pays.payer === 'plan' ? pays.plan : pays.budget}</p>}
              </div>
            )}
            {local && <p className="text-sm text-muted-foreground">Runs on its owner’s computer while Nexus is open there. Messages wait until then.</p>}
            <p className="text-sm text-muted-foreground">Runs at most {capOf(bot)} times an hour.</p>
          </Part>
        )}
        <Part
          title="Triggers"
          action={
            mine && (
              <AddMenu onPick={(start) => setForm({ start, group: [] })}>
                <Button size="sm" variant="ghost" icon={Plus}>
                  Add
                </Button>
              </AddMenu>
            )
          }
        >
          {query.isError && !triggers ? (
            <div className="flex items-center gap-2 text-sm">
              <p role="alert" className="flex-1 text-destructive">
                Couldn&apos;t load the triggers. {query.error.message}
              </p>
              <Button size="sm" onClick={() => void query.refetch()}>
                Try again
              </Button>
            </div>
          ) : (
            <Loaded ready={!!triggers} placeholder={<Skeleton width="60%" className="h-15" />} className="flex flex-col gap-2">
              {triggers?.length === 0 && <p className="text-sm text-muted-foreground">No triggers yet. Add one, or message the bot to run it.</p>}
              {groupsOf(triggers ?? []).map((group) => (
                <TriggerCard key={group[0]!.id} bot={bot} group={group} known={known} mine={mine} edit={(start) => setForm({ start, group })} />
              ))}
            </Loaded>
          )}
          <p className="text-xs text-pretty text-muted-foreground">{MISSED_RUNS}</p>
        </Part>
      </div>
      {editing && <EditBot bot={bot} close={() => setEditing(false)} />}
      {form && (
        <TriggerForm
          start={form.start}
          editing={form.group.length > 0}
          projects={bot.projects}
          cap={capOf(bot)}
          close={() => setForm(undefined)}
          save={(requests) => write(bot.id, form.group.length ? writesOf(form.group, requests) : requests.map((trigger) => ({ kind: 'post', trigger })))}
        />
      )}
    </div>
  )
}

const ProjectName = ({ id }: { id: string }) => <>{useProject(id)?.name ?? "a project you can't open"}</>

const Part = ({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) => (
  <section aria-label={title} className="flex flex-col gap-2.5">
    <div className="flex min-h-7 items-center">
      <h2 className="flex-1 text-sm font-medium text-muted-foreground">{title}</h2>
      {action}
    </div>
    {children}
  </section>
)

const SHOWN_REPOS = 3

/** One thing that wakes it. Several on GitHub that differ only in their repository are one. */
function TriggerCard({ bot, group, known, mine, edit }: { bot: Bot; group: Trigger[]; known: Known; mine: boolean; edit(draft: TriggerDraft): void }) {
  const first = group[0]!
  const [busy, setBusy] = useState(false)
  const zone = zoneOf(first)
  const title = titleOf(first, known) + (zone && ` (${zone})`)
  const never = neverLine(first)
  const repos = reposOf(group)
  const senders = first.allowedSenders.length
  // One that never runs does not open, but a Slack one that names its channel can be mended by a pick.
  const draft = never && first.kind !== 'slack' ? undefined : draftOf(group, known)
  // Why it never runs, else that it is off, else the rest.
  const meta = never
    ? []
    : !first.enabled
      ? ['Off']
      : [
          repos.slice(0, SHOWN_REPOS).join(', ') + (repos.length > SHOWN_REPOS ? ` +${repos.length - SHOWN_REPOS} more` : ''),
          nextOf(first, now()),
          first.kind !== 'time' && senders > 0 ? (senders === 1 ? 'Only you can trigger it' : `${senders} people can trigger it`) : '',
        ].filter(Boolean)
  const act = async (title: string, run: () => Promise<unknown>) => {
    setBusy(true)
    await run().catch(failed(title))
    setBusy(false)
  }
  const more = useRef<HTMLButtonElement>(null)
  const remove = () => {
    confirm({
      title: 'Delete this trigger?',
      body: 'It will no longer start the bot.',
      action: 'Delete',
      danger: true,
      run: () => write(bot.id, group.map(({ id }) => ({ kind: 'delete', id }))),
    })
    // The dialog has no trigger of its own. Return to this menu unless another overlay took its place.
    const off = useOverlay.subscribe(({ open }) => {
      off()
      if (!open) requestAnimationFrame(() => {
        if (document.activeElement === document.body && !useOverlay.getState().open) more.current?.focus()
      })
    })
  }
  const flip = (enabled: boolean) =>
    act("Couldn't change the trigger", async () => {
      try {
        for (const one of group) await call('bots.setTrigger', { bot: bot.id, id: one.id, trigger: { ...requestOf(one), enabled } })
      } finally {
        await triggersChanged(bot.id)
      }
    })
  return (
    <article aria-label={title} aria-busy={busy || undefined} className={cn('relative rounded-md bg-card px-3.5 py-3 ring-1 ring-border', busy && 'opacity-60')}>
      <div className="flex items-start gap-3">
        <span className="flex size-8 shrink-0 items-center justify-center rounded-control bg-well">
          <Icon icon={KIND_ICONS[first.kind] ?? Zap} size={16} className="text-icon" />
        </span>
        <div className="min-w-0 flex-1">
          <h3 className="flex text-base font-medium text-foreground">
            {mine && draft ? (
              // The whole card is its button; the switch and the menu lie over it.
              <button type="button" onClick={() => edit(draft)} className="transition-state min-w-0 truncate text-left after:absolute after:inset-0 after:rounded-md hover:after:bg-hover">
                {title}
              </button>
            ) : (
              <span className="truncate">{title}</span>
            )}
          </h3>
          <p title={first.prompt} className="line-clamp-2 text-sm text-pretty text-secondary">
            {first.prompt}
          </p>
          {meta.length > 0 && <p className="pt-1 text-xs text-muted-foreground tabular-nums">{meta.join(' · ')}</p>}
          {never && (
            <p className="flex items-start gap-1.5 pt-1 text-xs text-destructive">
              <Icon icon={CircleX} size={12} className="mt-0.5" /> {never}
            </p>
          )}
        </div>
        {mine && (
          <div className="relative flex shrink-0 items-center gap-1.5">
            {!never && <Switch label={`${title} is on`} checked={first.enabled} disabled={busy} onCheckedChange={(on) => void flip(on)} />}
            <Menu>
              <MenuTrigger asChild>
                <IconButton ref={more} icon={Ellipsis} label={`More for ${title}`} tooltip={false} disabled={busy} />
              </MenuTrigger>
              <MenuContent align="end">
                {draft && (
                  <MenuItem icon={Pencil} movesFocus onSelect={() => edit(draft)}>
                    Edit
                  </MenuItem>
                )}
                <MenuItem icon={Trash2} destructive movesFocus onSelect={remove}>
                  Delete…
                </MenuItem>
              </MenuContent>
            </Menu>
          </div>
        )}
      </div>
    </article>
  )
}
