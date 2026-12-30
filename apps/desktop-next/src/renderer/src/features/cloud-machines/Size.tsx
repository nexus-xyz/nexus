import { useQueryClient } from '@tanstack/react-query'
import { Row, Section, SHARED, useFailure } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { failed } from '@/models/notices'
import { call } from '@/services/platform'
import type { MachineSettings } from '@shared/rest/cloud'
import { Button } from '@/ui'
import { type Tile, Tiles } from '@/ui/Tiles'
import { shapeOf, SIZES, sizeName, useMachineSettings } from './sizes'

// How big the person's cloud machines are. Auto is what most need: it starts in the middle and grows by itself.

const BLOCKS: Record<string, number> = { small: 1, default: 2, large: 4, xlarge: 8 }

/** A machine drawn as blocks: each is 2 CPUs and 4 GB. Auto shows the ones it may add. */
function Blocks({ size }: { size: string }) {
  const auto = size === 'auto'
  const count = auto ? 4 : (BLOCKS[size] ?? 2)
  return (
    <span aria-hidden className="flex flex-1 items-center justify-center gap-1 bg-background">
      {Array.from({ length: count }, (_, at) => (
        <span key={at} className={cn('block h-7 w-2.5 rounded-xs', auto && at > 1 ? 'border border-dashed border-icon' : 'bg-icon')} />
      ))}
    </span>
  )
}

export function Size() {
  const settings = useMachineSettings()
  const client = useQueryClient()
  const access = useAccess()
  const failure = useFailure(settings.isError && !settings.data ? settings.error.message : undefined, () => settings.refetch())
  if (failure.said) return null
  if (settings.isError && !settings.data)
    return (
      <Section title="Size" anchor="size">
        <Row label={failure.shared ? SHARED : "Couldn't load the sizes"} hint={settings.error.message}>
          <Button size="sm" onClick={failure.retryAll}>
            Try again
          </Button>
        </Row>
      </Section>
    )
  if (!settings.data) return null
  const { size, sizes } = settings.data
  const pick = (next: string) => {
    if (next === size) return
    client.setQueryData<MachineSettings | null>(SIZES, (now) => now && { ...now, size: next })
    void call('cloud.setMachineSize', { size: next }).then(
      (saved) => client.setQueryData(SIZES, saved),
      (error: Error) => {
        void client.invalidateQueries({ queryKey: SIZES })
        failed("Couldn't change the size")(error)
      },
    )
  }
  const tiles: Tile<string>[] = [
    { value: 'auto', label: 'Auto', hint: 'Grows if needed', picture: <Blocks size="auto" /> },
    ...sizes.map((one) => ({ value: one.id, label: sizeName(one.id), hint: shapeOf(one), locked: !one.allowed, picture: <Blocks size={one.id} /> })),
  ]
  const missing = sizes.find((one) => !one.allowed)
  const picked = sizes.find((one) => one.id === size)
  const cost = !picked || picked.hours === 1 ? '' : picked.hours > 1 ? ` Costs ${picked.hours === 2 ? 'twice' : `${picked.hours} times`} as much as Medium.` : ' Costs half as much as Medium.'
  return (
    <Section
      title="Size"
      anchor="size"
      foot={size === 'auto' ? undefined : `For new machines, and for sleeping ones when they wake.${cost}`}
      action={
        missing && access.can('org.billing') ? (
          <Button size="sm" variant="ghost" onClick={() => navigate('settings', { section: 'billing', row: 'plan' })}>
            Upgrade for {sizeName(missing.id)}
          </Button>
        ) : undefined
      }
    >
      <div className="py-4">
        <Tiles low label="Size" value={size} options={tiles} onPick={pick} />
      </div>
    </Section>
  )
}
