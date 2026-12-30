import { useQuery } from '@tanstack/react-query'
import type { AwakeChange, Keep } from '@shared/rest/cloud'
import { More, Row, Section, SHARED, useFailure, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Select, Switch } from '@/ui'
import { choices, minutesLabel } from './words'

const SLEEP = [5, 15, 30, 60, 120, 240]
const ANSWER = [0, 15, 30, 60, 120, 240]
const HOLDS = [60, 120, 240, 480, 720, 1440]

const WORK: [Keep, string, string][] = [
  ['commands', 'Background commands', ''],
  ['previews', 'Dev servers with an open preview', ''],
  ['browser', 'Browser work', "A tab that an agent is using or you're watching."],
  ['mcp', 'MCP tool calls', ''],
  ['subagents', 'Sub-agents and subsessions', ''],
  ['agentRequests', 'Agent requests', 'An agent can ask to stay awake, with a reason and an end time.'],
]

/** When cloud machines sleep, and what keeps them awake. Gateway keeps these for the person, on every device. */
export function CloudAwake() {
  const read = useQuery({ queryKey: ['cloud-awake'], queryFn: () => call('cloud.awake'), retry: false })
  const { save, status, busy } = useSave(['cloud-awake'])
  const settings = read.data
  const failure = useFailure(read.isError && !settings ? read.error.message : undefined, () => read.refetch())
  if (failure.said) return null
  if (read.isError && !settings)
    return (
      <Section anchor="sleep">
        <Row label={failure.shared ? SHARED : "Couldn't load the sleep settings"} hint={read.error.message}>
          <Button size="sm" onClick={failure.retryAll}>
            Try again
          </Button>
        </Row>
      </Section>
    )
  if (!settings) return null
  const set = (change: AwakeChange) => void save(() => call('cloud.setAwake', change))
  const pick = (label: string, hint: string, value: number, values: number[], change: (minutes: number) => AwakeChange, anchor?: string) => (
    <Row label={label} anchor={anchor} hint={hint}>
      <Select label={label} value={String(value)} options={values.map((m) => ({ value: String(m), label: minutesLabel(m) }))} disabled={busy} onValueChange={(v) => set(change(Number(v)))} />
    </Row>
  )
  const { sleepAfterMinutes, orgSleepMinutes } = settings
  return (
    <>
      <Section anchor="sleep" action={status}>
        <Row label="Sleep after" hint="How long the machine stays awake after the last message or agent work.">
          <Select
            label="Sleep after"
            value={String(sleepAfterMinutes ?? 'default')}
            options={[
              { value: 'default', label: `Organization default${orgSleepMinutes === null ? '' : ` (${minutesLabel(orgSleepMinutes)})`}` },
              ...choices(SLEEP, sleepAfterMinutes, settings.sleepMaxMinutes).map((m) => ({ value: String(m), label: minutesLabel(m) })),
            ]}
            disabled={busy}
            onValueChange={(v) => set({ sleepAfterMinutes: v === 'default' ? null : Number(v) })}
          />
        </Row>
        {pick('Wait for your answer', 'How long the machine stays awake after an agent asks you something.', settings.answerWaitMinutes, choices(ANSWER, settings.answerWaitMinutes), (answerWaitMinutes) => ({ answerWaitMinutes }))}
      </Section>
      <Section title="Keep awake for" foot="A machine never sleeps while an agent is working. Scheduled runs wake a sleeping machine." anchor="keeps">
        {WORK.map(([keep, label, hint]) => (
          <Row key={keep} label={label} hint={hint || undefined}>
            <Switch label={label} checked={settings.keeps[keep]} disabled={busy} onCheckedChange={(on) => set({ keeps: { [keep]: on } })} />
          </Row>
        ))}
      </Section>
      <More holds={['holds']}>
        {pick('Maximum time per task', 'How long one task can keep the machine awake.', settings.taskHoldMinutes, choices(HOLDS, settings.taskHoldMinutes), (taskHoldMinutes) => ({ taskHoldMinutes }), 'holds')}
        {pick('Maximum time without sleep', 'How long tasks can keep the machine awake without a break.', settings.machineHoldMinutes, choices(HOLDS, settings.machineHoldMinutes, settings.holdMaxMinutes), (machineHoldMinutes) => ({ machineHoldMinutes }))}
      </More>
    </>
  )
}
