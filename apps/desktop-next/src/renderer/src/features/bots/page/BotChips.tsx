import { useQuery } from '@tanstack/react-query'
import { Check, Wallet } from 'lucide-react'
import type { Bot, BotChange } from '@shared/rest/bots'
import { Chip } from '@/features/composer'
import { ModelPicker, type Picked } from '@/features/model-picker'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { dollarsOf } from '@/lib/format'
import { Icon, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { agentOf, BOT_AGENTS } from '../rules/bots'
import { paysFor, type PaysFor } from '../rules/pays'
import { type Offered, planLocked, useOffered, usePayer, usePlanRow, usePays } from './pay'

type Runs = Pick<Bot, 'agent' | 'model' | 'effort' | 'fast' | 'pays' | 'owner' | 'runsOn' | 'projects'>

/** Another agent has other models: it starts on its own. */
export const changeOf = ({ agent, model, effort, fast, payer }: Picked): BotChange => ({
  ...(agent !== undefined && { agent: BOT_AGENTS.find((one) => one.agent === agent)?.key ?? agent, effort: null }),
  ...((agent !== undefined || model !== undefined) && { model: model || null }),
  ...(effort !== undefined && { effort: effort || null }),
  ...(fast !== undefined && { fast }),
  ...(payer && { pays: payer === 'subscription' ? 'plan' : 'credits' }),
})

export function BotModel({ bot, unpaid, onPick, words }: { bot: Runs; /** Nobody pays yet. */ unpaid?: boolean; onPick(change: BotChange, offered: Offered | undefined): void; words?: string }) {
  const { offered, project } = useOffered(bot.agent, bot.model, bot.projects)
  const { org, plansAllowed, chatgpt } = usePayer()
  const pays = paysFor(bot, org, plansAllowed, chatgpt)
  const pick = (picked: Picked) => {
    const change = changeOf(picked)
    // The picker lists the plans that a session can run on. A bot takes fewer.
    const checkPlan = change.pays === 'plan' || (change.agent && !change.pays && bot.pays === 'plan')
    const locked = checkPlan && planLocked(paysFor({ ...bot, agent: change.agent ?? bot.agent, pays: 'credits' }, org, plansAllowed, chatgpt), plansAllowed, picked.account)
    if (locked) notify('This bot can’t run on that plan', { description: locked })
    else onPick(change, offered)
  }
  return (
    <span title={words} className="flex min-w-0">
      {/* A level that is set stays in sight, and can be taken away, also on a model that offers none. */}
      <ModelPicker
        at={project ? { server: 'cloud', project, where: { kind: 'cloud' } } : undefined}
        agent={agentOf(bot.agent)}
        model={bot.model}
        effort={bot.effort}
        mode={undefined}
        provider={unpaid ? undefined : pays?.payer === 'plan' || bot.runsOn === 'local' ? `subscription:${agentOf(bot.agent)}:own` : 'nexus'}
        fast={bot.fast || undefined}
        choices={offered}
        main={false}
        onPick={pick}
      />
    </span>
  )
}

/** Who pays for the bot's runs. `title`: what stands over the two. */
export function BotPays({ bot, title, open, onOpenChange, onPick, disabled }: { bot: Runs; title: string; open?: boolean; onOpenChange?(open: boolean): void; onPick(pays: 'plan' | 'credits'): void; disabled?: boolean }) {
  const pays = usePays(bot)
  if (!pays) return null
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>
        <Chip icon={Wallet} aria-label={`Billed to: ${pays.payer === 'plan' ? pays.plan : pays.budget}`}>
          {pays.payer === 'plan' ? pays.plan : pays.budget}
        </Chip>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-80">
        <Payers pays={pays} title={title} onPick={onPick} disabled={disabled} />
      </PopoverContent>
    </Popover>
  )
}

function Payers({ pays, title, onPick, disabled }: { pays: PaysFor; title: string; onPick(pays: 'plan' | 'credits'): void; disabled?: boolean }) {
  const spend = useQuery({ queryKey: ['usage', 'spend'], queryFn: () => call('usage.spend') }).data
  const left = spend && `${dollarsOf(spend.spentUsd)} spent this ${spend.period}${spend.remainingUsd !== null && spend.remainingUsd <= 0 ? ', used up' : ''}`
  const plan = usePlanRow(pays)
  const rows = [
    ...(plan ? [{ value: 'plan' as const, payer: 'plan', name: pays.plan, ...plan }] : []),
    { value: 'credits' as const, payer: 'budget', name: pays.budget, detail: left ?? '', off: false },
  ]
  return (
    <div className="flex flex-col gap-2">
      <p className="text-xs text-faint">{title}</p>
      <div role="radiogroup" aria-label={title} className="flex flex-col gap-1">
        {rows.map((row) => (
          <button
            key={row.value}
            type="button"
            role="radio"
            aria-checked={row.payer === pays.payer}
            disabled={row.off || disabled}
            onClick={() => row.payer !== pays.payer && onPick(row.value)}
            className={cn(
              'transition-state flex flex-col gap-0.5 rounded-control px-2.5 py-2 text-left ring-1 ring-ring-control ring-inset enabled:hover:bg-hover aria-checked:bg-selected',
              row.off && 'text-faint',
            )}
          >
            <span className="flex items-center justify-between gap-2 text-sm font-medium">
              {row.name}
              {row.payer === pays.payer && <Icon icon={Check} size={14} className="shrink-0 text-foreground" />}
            </span>
            {row.detail && <span className="text-xs text-pretty text-muted-foreground">{row.detail}</span>}
          </button>
        ))}
      </div>
      {pays.agent === 'codex' && pays.payer === 'plan' && plan && !plan.off && (
        <button type="button" className="focus-ring self-start rounded-sm text-xs font-medium text-secondary hover:text-foreground" disabled={disabled} onClick={() => onPick('plan')}>
          Authorize the current ChatGPT login
        </button>
      )}
      <p className="text-xs text-pretty text-muted-foreground">Applies to all future runs of this bot, including scheduled ones.</p>
      <div className="-mx-1 flex gap-1 border-t border-border pt-2">
        {[
          ['Plans in Settings', 'agents'],
          ['Usage in Settings', 'usage'],
        ].map(([label, section]) => (
          <button key={section} type="button" onClick={() => navigate('settings', { section: section! })} className="focus-ring rounded-sm px-1 text-xs text-muted-foreground hover:text-foreground">
            {label}
          </button>
        ))}
      </div>
    </div>
  )
}
