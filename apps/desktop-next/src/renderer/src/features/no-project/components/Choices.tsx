import { useQuery } from '@tanstack/react-query'
import { Chip } from '@/features/composer'
import { modelName } from '@/lib/format'
import { useScopeEpoch } from '@/models/scope'
import { call } from '@/services/platform'
import { AgentMark, markOfModel, Menu, MenuCheckItem, MenuContent, MenuLabel, MenuTrigger } from '@/ui'

/** The model that answers: Auto, or one of Gateway's. One the organization cannot use says why. */
export function ModelChip({ value, onPick }: { value: string | undefined; onPick(model: string | undefined): void }) {
  const epoch = useScopeEpoch()
  const models = useQuery({ queryKey: ['cloud-models', epoch], staleTime: 60_000, queryFn: () => call('policy.models') })
  const picked = value && value !== 'nexus/auto' ? value : undefined
  const now = models.data?.find(({ id }) => id === picked)
  const name = picked ? (now?.name ?? modelName(picked)) : 'Auto'
  return (
    <Menu>
      <MenuTrigger asChild>
        <Chip mark={<AgentMark of={picked ? markOfModel(picked) ?? now?.provider : 'nexus'} size={14} />}>{name}</Chip>
      </MenuTrigger>
      <MenuContent className="w-80">
        <MenuCheckItem checked={!picked} mark={<AgentMark of="nexus" />} hint="Nexus picks" onSelect={() => onPick(undefined)}>
          Auto
        </MenuCheckItem>
        {models.data?.map(({ id, name, provider, allowed, comingSoon }) => (
          <MenuCheckItem key={id} checked={id === picked} mark={<AgentMark of={markOfModel(id, provider)} />} disabled={!allowed || comingSoon} hint={comingSoon ? 'Coming soon' : allowed ? undefined : 'Blocked by policy'} onSelect={() => onPick(id)}>
            {name}
          </MenuCheckItem>
        ))}
        {models.isError && <MenuLabel>Couldn&apos;t load the models</MenuLabel>}
      </MenuContent>
    </Menu>
  )
}
