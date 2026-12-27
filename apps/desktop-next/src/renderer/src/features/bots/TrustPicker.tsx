import type { Trust } from '@shared/rest/bots'
import { Select } from '@/ui'
import { TRUST } from './rules/trust'

/** `unset`: what a new bot gets when nothing is picked. */
export function TrustPicker({ value, onChange, unset }: { value: Trust | undefined; onChange(value: Trust | undefined): void; unset?: string }) {
  const means = TRUST.find((one) => one.value === value)?.means
  return (
    <>
      <Select<string>
        className="w-full"
        label="Trust"
        value={value ?? 'unset'}
        onValueChange={(next) => onChange(next === 'unset' ? undefined : (next as Trust))}
        options={[...(unset ? [{ value: 'unset', label: unset }] : []), ...TRUST.map(({ value, label }) => ({ value, label }))]}
      />
      {means && <p className="text-xs font-normal text-pretty text-muted-foreground">{means}</p>}
    </>
  )
}
