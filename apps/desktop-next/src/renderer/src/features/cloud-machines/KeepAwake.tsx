import { useQuery } from '@tanstack/react-query'
import type { AwakeChange, Keep } from '@shared/rest/cloud'
import { Block, More, Row, Section, SHARED, useFailure, useSave } from '@/features/settings'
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

const useAwake = () => useQuery({ queryKey: ['cloud-awake'], queryFn: () => call('cloud.awake'), retry: false })
type Save = ReturnType<typeof useSave>

function Minutes({ label, hint, value, values, change, anchor, saving }: { label: string; hint: string; value: number; values: number[]; change(minutes: number): AwakeChange; anchor?: string; saving: Save }) {
  return (
    <Row label={label} anchor={anchor} hint={hint}>
      <Select label={label} value={String(value)} options={values.map((m) => ({ value: String(m), label: minutesLabel(m) }))} disabled={saving.busy} onValueChange={(v) => void saving.save(() => call('cloud.setAwake', change(Number(v))))} />
    </Row>
  )
}

/** When cloud machines sleep. Gateway keeps this for the person, on every device. */
export function Sleep() {
  const read = useAwake()
  const saving = useSave(['cloud-awake'])
  const settings = read.data
  const failure = useFailure(read.isError && !settings ? read.error.message : undefined, () => read.refetch())
  if (failure.said) return null
  if (read.isError && !settings)
    return (
      <Section title="Sleep" anchor="sleep">
        <Row label={failure.shared ? SHARED : "Couldn't load the sleep settings"} hint={read.error.message}>
          <Button size="sm" onClick={failure.retryAll}>
            Try again
          </Button>
        </Row>
      </Section>
    )
  if (!settings) return null
  const { sleepAfterMinutes, orgSleepMinutes, answerWaitMinutes } = settings
  return (
    <Section title="Sleep" anchor="sleep" action={saving.status} foot="A machine never sleeps while an agent is working. Scheduled runs wake a sleeping machine.">
      <Row label="Sleep after" hint="How long the machine stays awake after the last message or agent work.">
        <Select
          label="Sleep after"
          value={String(sleepAfterMinutes ?? 'default')}
          options={[
            { value: 'default', label: `Organization default${orgSleepMinutes === null ? '' : ` (${minutesLabel(orgSleepMinutes)})`}` },
            ...choices(SLEEP, sleepAfterMinutes, settings.sleepMaxMinutes).map((m) => ({ value: String(m), label: minutesLabel(m) })),
          ]}
          disabled={saving.busy}
          onValueChange={(v) => void saving.save(() => call('cloud.setAwake', { sleepAfterMinutes: v === 'default' ? null : Number(v) }))}
        />
      </Row>
      <Minutes label="Wait for your answer" hint="How long the machine stays awake after an agent asks you something." value={answerWaitMinutes} values={choices(ANSWER, answerWaitMinutes)} change={(answerWaitMinutes) => ({ answerWaitMinutes })} saving={saving} />
    </Section>
  )
}

/** What keeps a machine awake, and for how long at most: few need it. */
export function AwakeMore() {
  const { data: settings } = useAwake()
  const saving = useSave(['cloud-awake'])
  if (!settings) return null
  return (
    <More holds={['keeps', 'holds']}>
      <Block label="Keep awake for" anchor="keeps" action={saving.status}>
        <div className="divide-y divide-border">
          {WORK.map(([keep, label, hint]) => (
            <Row key={keep} label={label} hint={hint || undefined}>
              <Switch label={label} checked={settings.keeps[keep]} disabled={saving.busy} onCheckedChange={(on) => void saving.save(() => call('cloud.setAwake', { keeps: { [keep]: on } }))} />
            </Row>
          ))}
        </div>
      </Block>
      <Minutes label="Maximum time per task" anchor="holds" hint="How long one task can keep the machine awake." value={settings.taskHoldMinutes} values={choices(HOLDS, settings.taskHoldMinutes)} change={(taskHoldMinutes) => ({ taskHoldMinutes })} saving={saving} />
      <Minutes label="Maximum time without sleep" hint="How long tasks can keep the machine awake without a break." value={settings.machineHoldMinutes} values={choices(HOLDS, settings.machineHoldMinutes, settings.holdMaxMinutes)} change={(machineHoldMinutes) => ({ machineHoldMinutes })} saving={saving} />
    </More>
  )
}
