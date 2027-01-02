import { Building2, Lock, User, Users } from 'lucide-react'
import { useState } from 'react'
import type { Bot, NewBot, RunsOn } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { cn } from '@/lib/cn'
import { Button, Dialog, Icon, Input, Segmented, Swap } from '@/ui'
import { keep, startBots, useAdmin, useBots } from '../api'
import { Facet } from '../Facet'
import { BotModel } from '../page/BotChips'
import { useNewPays } from '../page/pay'
import { BOT_AGENTS, NAME_MAX, ownerLine, PLAN_CANT_PAY, refusalLine } from '../rules/bots'
import { needsComputer } from '../rules/pays'
import { nameFix } from '../rules/draft'
import { LOOKS, lookOf, type Look, nextUnused } from '../rules/facet'
import { greetingOf } from '../rules/hello'
import { runsOnFor } from '../rules/runsOn'
import { RunsOnPicker, useRunsOnPlaces } from '../RunsOnPicker'

type Refusal = { status?: number; code?: string | null; message: string }

/** A bot's name, icon and model. What it does it asks for itself, in its chat. `company`: it starts as the organization's own bot. */
export function NewBotDialog({ close, company = false }: { close(): void; company?: boolean }) {
  const { orgName, personal } = useAccess()
  // Owners and admins choose whose bot it is. Personal unless they came for the company's: Gateway refuses the rest.
  const admin = useAdmin()
  const chooses = !personal && admin
  const [owner, setOwner] = useState<'person' | 'company'>(company ? 'company' : 'person')
  const bots = useBots().data ?? []
  const [name, setName] = useState('')
  const [look, setLook] = useState<Look>()
  const [runs, setRuns] = useState<Pick<Bot, 'agent' | 'model' | 'effort' | 'fast' | 'pays'>>({ agent: BOT_AGENTS[0].key, fast: false })
  const [fix, setFix] = useState<string>()
  const [refusal, setRefusal] = useState<string>()
  // Create was pressed while nobody pays for it.
  const [asked, setAsked] = useState(false)
  // Gateway says that the plan can't pay for it.
  const [cantPay, setCantPay] = useState<string>()
  const [creating, setCreating] = useState(false)
  const [picked, setPicked] = useState<RunsOn>()
  const places = useRunsOnPlaces(owner)
  const runsOn = runsOnFor(picked, places)
  const local = runsOn === 'local'

  // Until the person picks: the first look that no bot of theirs has.
  const shown = look ?? nextUnused(bots.map(lookOf))
  const owned = owner === 'company'
  // The person's plan when it can pay. The budget only when they say so: here, or in the model picker.
  const paid = useNewPays({ ...runs, owner, runsOn: 'cloud' })
  // On this computer the agent runs on its own sign-in here: no budget pays for it.
  const { pays, budget, missing } = local ? { pays: 'plan' as const, budget: paid.budget, missing: undefined } : paid
  const bot = { ...runs, pays, owner, runsOn, projects: [] as string[] }

  const unpaid = cantPay ?? (asked ? missing : undefined)

  const create = async (payer = pays) => {
    if (creating) return
    const wrong = nameFix(
      name,
      bots.map((one) => one.name),
    )
    setFix(wrong)
    setRefusal(undefined)
    setAsked(!payer)
    setCantPay(undefined)
    if (wrong || !payer) return
    // A person's own bot is theirs alone until they share it. The company's is there for its people.
    const draft: NewBot = { ...runs, name: name.trim(), job: '', greeting: greetingOf(name), owner, avatar: shown, pays: payer, runsOn, projects: [], audience: owned ? 'projects' : 'private' }
    setCreating(true)
    const same = samePerson()
    let made: Bot
    try {
      made = await call('bots.create', draft)
    } catch (error) {
      if (!same()) return
      const refused = error as Refusal
      const say = refused.code === PLAN_CANT_PAY ? setCantPay : setRefusal
      say(refusalLine(refused, draft.agent, draft.model, owned ? orgName : undefined))
      setCreating(false)
      // The answer can be lost after the bot was made: the list says so, and its name is then taken.
      return void queryClient.invalidateQueries({ queryKey: ['bots'] })
    }
    if (!same()) return
    keep(made)
    if (needsComputer(made)) startBots(true)
    close()
    navigate('bot', { bot: made.id })
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !creating && close()}
      title={owned && !chooses ? `New bot for ${orgName}` : 'New bot'}
      // Wider with the choice of place, so that the model keeps its name beside it.
      className={places.length > 1 ? 'w-[min(640px,calc(100vw-32px))]' : 'w-[min(420px,calc(100vw-32px))]'}
      end={
        chooses && (
          <Segmented
            size="sm"
            label="Whose bot"
            value={owner}
            onValueChange={(next) => (setOwner(next), setRefusal(undefined), setCantPay(undefined), setAsked(false))}
            options={[
              { value: 'person', label: <><Icon icon={User} size={14} />Personal</> },
              { value: 'company', label: <><Icon icon={Building2} size={14} /><span className="max-w-32 truncate">{orgName || 'Organization'}</span></> },
            ]}
          />
        )
      }
      footer={
        <div className="flex min-w-0 flex-1 items-center gap-2 phone:flex-wrap phone:justify-end">
          <div className="-ml-2 flex min-w-0 flex-1 phone:basis-full">
            <BotModel bot={bot} unpaid={!!missing} onPick={({ model, effort, ...rest }) => (setCantPay(undefined), setRuns((was) => ({ ...was, ...rest, ...(model !== undefined && { model: model ?? undefined }), ...(effort !== undefined && { effort: effort ?? undefined }) })))} />
            <RunsOnPicker owner={owner} value={runsOn} onChange={(next) => (setPicked(next), setCantPay(undefined), setAsked(false))} />
          </div>
          <Button disabled={creating} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" loading={creating} onClick={() => void create()}>
            {creating ? 'Creating…' : 'Create bot'}
          </Button>
        </div>
      }
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(event) => {
          event.preventDefault()
          void create()
        }}
      >
        <div className="flex flex-col gap-1.5">
          <Input autoFocus aria-label="Name" placeholder="Name" maxLength={NAME_MAX} value={name} aria-invalid={!!fix} onChange={(event) => (setName(event.target.value), setFix(undefined))} />
          {(fix ?? refusal) && (
            <p role="alert" className="text-sm text-destructive">
              {fix ?? refusal}
            </p>
          )}
          {unpaid && !fix && (
            <div role="alert" className="flex flex-wrap items-center justify-end gap-3 text-sm">
              <p className="min-w-52 flex-1 text-pretty">{unpaid}</p>
              <Button size="sm" onClick={() => (setRuns((was) => ({ ...was, pays: 'credits' })), void create('credits'))}>
                Use {budget}
              </Button>
            </div>
          )}
        </div>
        <div role="radiogroup" aria-label="Icon" className="flex flex-wrap gap-1.5">
          {LOOKS.map((one) => (
            <button
              key={one}
              type="button"
              role="radio"
              aria-checked={one === shown}
              aria-label={one}
              onClick={() => setLook(one)}
              className={cn('transition-state press flex size-10 items-center justify-center rounded-control text-foreground ring-inset hover:bg-hover', one === shown ? 'bg-selected ring-2 ring-foreground' : 'ring-1 ring-ring-control')}
            >
              <Facet look={one} size={24} />
            </button>
          ))}
        </div>
        {chooses && (
          // One line, whoever owns it: the dialog keeps its height when the choice changes.
          <Swap of={owner} line className="h-5 text-sm text-muted-foreground">
            <Icon icon={owned ? Users : Lock} size={14} className="shrink-0 text-icon" />
            <span className="ml-1.5 truncate">{ownerLine(owner, orgName)}</span>
          </Swap>
        )}
      </form>
    </Dialog>
  )
}
