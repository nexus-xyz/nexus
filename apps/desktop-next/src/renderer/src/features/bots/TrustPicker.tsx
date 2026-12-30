import type { Trust } from '@shared/rest/bots'
import { Select } from '@/ui'
import { TRUST } from './rules/trust'

export function TrustPicker({ value, onChange }: { value: Trust; onChange(value: Trust): void }) {
  const means = TRUST.find((one) => one.value === value)?.means
  return (
    <>
      <Select<Trust>
        className="w-full"
        label="Trust"
        value={value}
        onValueChange={onChange}
        options={TRUST.map(({ value, label }) => ({ value, label }))}
      />
      {means && <p className="text-xs font-normal text-pretty text-muted-foreground">{means}</p>}
    </>
  )
}
