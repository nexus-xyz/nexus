import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm } from '@/features/settings'
import { Button, Input, Select } from '@/ui'
import type { TeamBudget } from '@shared/rest/teams'
import { isUsd, usd } from './format'

export type Period = TeamBudget['period']
export type Counted = Pick<TeamBudget, 'limitUsd' | 'spentUsd' | 'reservedUsd' | 'period'>
export const PER = { day: 'today', week: 'this week', month: 'this month' }
const EVERY = [
  { value: 'day', label: 'Every day' },
  { value: 'week', label: 'Every week' },
  { value: 'month', label: 'Every month' },
]

/** The amount and how often it starts again. Nothing is saved before the person says yes to what it does. */
export function SetBudget({ name, budget, who, queryKey, save, remove, close }: { name: string; budget?: Counted; /** "New calls stop when …" */ who: string; queryKey: string[]; save(usd: string, period: Period): Promise<void>; remove?(): Promise<void>; close(): void }) {
  const client = useQueryClient()
  const [text, setText] = useState(budget ? String(budget.limitUsd) : '')
  const [period, setPeriod] = useState<Period>(budget?.period ?? 'month')
  // The page shows the new figures only after Gateway took them.
  const run = (change: () => Promise<void>) => async () => {
    try {
      await change()
      close()
    } finally {
      await client.invalidateQueries({ queryKey })
    }
  }
  const ask = () => {
    const amount = text.trim()
    // What was used is known for the period the budget counts now.
    const used = budget && period === budget.period ? budget.spentUsd + budget.reservedUsd : null
    const stops = used !== null && used >= Number(amount)
    confirm({
      title: `Set the budget of ${name} to ${usd(Number(amount))} ${EVERY.find((one) => one.value === period)!.label.toLowerCase()}?`,
      body: stops ? `${name} already used ${usd(used)} ${PER[period]}. New calls stop at once. Calls running now finish.` : `New calls stop when ${who}.${used === null ? ` If that much is already used ${PER[period]}, calls stop at once.` : ''}`,
      action: 'Set',
      danger: stops,
      run: run(() => save(amount, period)),
    })
  }
  return (
    <form
      className="flex flex-wrap items-center gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        if (isUsd(text)) ask()
      }}
      onKeyDown={(e) => e.key === 'Escape' && close()}
    >
      <div className="w-28">
        <Input autoFocus aria-label={`Budget of ${name} in US dollars`} inputMode="decimal" placeholder="12.50" value={text} aria-invalid={text !== '' && !isUsd(text)} onChange={(e) => setText(e.target.value)} />
      </div>
      <Select label="How often" value={period} onValueChange={(value) => setPeriod(value as Period)} options={EVERY} />
      <Button size="sm" type="submit" disabled={!isUsd(text)}>
        Save
      </Button>
      <Button size="sm" variant="ghost" onClick={close}>
        Cancel
      </Button>
      {remove && (
        <Button size="sm" variant="ghost" onClick={() => confirm({ title: `Remove the budget of ${name}?`, body: 'Only the organization and per person budgets limit it then.', action: 'Remove', run: run(remove) })}>
          Remove budget
        </Button>
      )}
    </form>
  )
}
