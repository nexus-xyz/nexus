import { useState } from 'react'
import type { Bot, NewBot } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { cn } from '@/lib/cn'
import { Button, Dialog, Input } from '@/ui'
import { keep, startBots, useBots } from '../api'
import { Facet } from '../Facet'
import { BotModel } from '../page/BotChips'
import { useNewPays } from '../page/pay'
import { BOT_AGENTS, NAME_MAX, PLAN_CANT_PAY, refusalLine } from '../rules/bots'
import { needsComputer } from '../rules/pays'
import { nameFix } from '../rules/draft'
import { LOOKS, lookOf, type Look, nextUnused } from '../rules/facet'
import { greetingOf } from '../rules/hello'

type Refusal = { status?: number; code?: string | null; message: string }

/** A bot's name, icon and model. What it does it asks for itself, in its chat. `company`: the organization's own bot. */
export function NewBotDialog({ close, company = false }: { close(): void; company?: boolean }) {
  const { orgName } = useAccess()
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

  // Until the person picks: the first look that no bot of theirs has.
  const shown = look ?? nextUnused(bots.map(lookOf))
  const owner = company ? 'company' : 'person'
  // The person's plan when it can pay. The budget only when they say so: here, or in the model picker.
  const { pays, budget, missing } = useNewPays({ ...runs, owner, runsOn: 'cloud' })
  const bot = { ...runs, pays, owner, runsOn: 'cloud', projects: [] as string[] } as const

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
    const draft: NewBot = { ...runs, name: name.trim(), job: '', greeting: greetingOf(name), owner, avatar: shown, pays: payer, projects: [], audience: company ? 'projects' : 'private' }
    setCreating(true)
    const same = samePerson()
    let made: Bot
    try {
      made = await call('bots.create', draft)
    } catch (error) {
      if (!same()) return
      const refused = error as Refusal
      const say = refused.code === PLAN_CANT_PAY ? setCantPay : setRefusal
      say(refusalLine(refused, draft.agent, draft.model))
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
      title={company ? `New bot for ${orgName}` : 'New bot'}
      className="w-[min(420px,calc(100vw-32px))]"
      footer={
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <div className="-ml-2 flex min-w-0 flex-1">
            <BotModel bot={bot} unpaid={!!missing} onPick={({ model, effort, ...rest }) => (setCantPay(undefined), setRuns((was) => ({ ...was, ...rest, ...(model !== undefined && { model: model ?? undefined }), ...(effort !== undefined && { effort: effort ?? undefined }) })))} />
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
            <div role="alert" className="flex items-center gap-3 text-sm">
              <p className="min-w-0 flex-1 text-pretty">{unpaid}</p>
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
      </form>
    </Dialog>
  )
}
