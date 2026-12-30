import { useQuery } from '@tanstack/react-query'
import { Zap } from 'lucide-react'
import type { Bot } from '@shared/rest/bots'
import { Button, Tooltip } from '@/ui'
import { runNow, runsQuery, startBots, useActing } from '../api'
import { resumeBlocked } from '../rules/bots'
import { needsComputer, PLAN_WAITS } from '../rules/pays'
import { live } from '../rules/runs'
import { usePays } from './pay'

/** Starts one run now. Its tooltip and the notice say who pays for it. */
export function RunButton({ bot, held, compact }: { bot: Bot; held?: string; compact?: boolean }) {
  const pays = usePays(bot)
  const acting = useActing((s) => !!s[bot.id])
  // A bot does one thing at a time, so behind another run this one waits.
  const behind = useQuery(runsQuery(bot.id)).data?.some(live)
  const payer = pays && `Billed to ${pays.payer === 'plan' ? pays.plan : `the ${pays.budget}`}`
  const why = held ?? (bot.paused ? (resumeBlocked(bot.pausedReason) ?? 'Resume it to run it.') : undefined)
  const press = () => {
    const paid = pays && `Billing: ${pays.payer === 'plan' ? pays.plan : pays.budget}.`
    if (pays?.payer === 'plan' && needsComputer(bot)) return runNow(bot, `${paid} ${PLAN_WAITS}`, 'Run queued').then(() => startBots(false))
    return behind ? runNow(bot, [`It starts after the run under way.`, paid].filter(Boolean).join(' '), 'Run queued') : runNow(bot, paid)
  }
  const button = (
    <Button size="sm" variant="ghost" className={compact ? '@max-[560px]:size-7 @max-[560px]:px-0' : undefined} icon={Zap} disabled={acting || !!why} onClick={() => void press()}>
      <span className={compact ? '@max-[560px]:sr-only' : undefined}>Run now</span>
    </Button>
  )
  const label = why ?? (compact ? ['Run now', payer].filter(Boolean).join(' · ') : payer)
  if (!label) return button
  return (
    <Tooltip label={label}>
      <span tabIndex={why ? 0 : undefined}>{button}</span>
    </Tooltip>
  )
}
