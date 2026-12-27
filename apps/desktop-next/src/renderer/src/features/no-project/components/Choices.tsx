import { useQuery } from '@tanstack/react-query'
import { Globe, Users } from 'lucide-react'
import { Chip } from '@/features/composer'
import { cn } from '@/lib/cn'
import { modelName } from '@/lib/format'
import { useScopeEpoch } from '@/models/scope'
import { call } from '@/services/platform'
import { AgentMark, Button, Menu, MenuCheckItem, MenuContent, MenuLabel, MenuTrigger } from '@/ui'
import type { Offered, Picked } from '../choices'

interface Props {
  picked: Picked
  offered: Offered | undefined
  onPick(change: Picked): void
}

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
        <Chip mark={<AgentMark of={picked ? now?.provider : 'nexus'} size={14} />}>{name}</Chip>
      </MenuTrigger>
      <MenuContent className="w-80">
        <MenuCheckItem checked={!picked} mark={<AgentMark of="nexus" />} hint="Nexus picks" onSelect={() => onPick(undefined)}>
          Auto
        </MenuCheckItem>
        {models.data?.map(({ id, name, provider, allowed, comingSoon }) => (
          <MenuCheckItem key={id} checked={id === picked} mark={<AgentMark of={provider} />} disabled={!allowed || comingSoon} hint={comingSoon ? 'Coming soon' : allowed ? undefined : 'Blocked by policy'} onSelect={() => onPick(id)}>
            {name}
          </MenuCheckItem>
        ))}
        {models.isError && <MenuLabel>Couldn&apos;t load the models</MenuLabel>}
      </MenuContent>
    </Menu>
  )
}

/** Model, web search and team, beside the message of a new session with no project, in the cloud. */
export function CloudChoiceChips({ picked, offered, onPick }: Props) {
  const searching = picked.webSearch ?? true
  const team = offered?.teams.find(({ slug }) => slug === (picked.team ?? offered.defaultTeam))
  return (
    <>
      <ModelChip value={picked.model} onPick={(model) => onPick({ model })} />
      {offered?.settings && offered.webSearch && (
        <Button variant="ghost" size="sm" icon={Globe} aria-pressed={searching} className={cn('font-normal!', searching ? 'text-secondary!' : 'text-faint!')} onClick={() => onPick({ webSearch: !searching })}>
          {searching ? 'Web search' : 'No web search'}
        </Button>
      )}
      {offered?.settings && offered.teams.length > 0 && (
        <Menu>
          <MenuTrigger asChild>
            <Chip icon={Users} aria-label={`Team: ${team?.name ?? 'none'}`}>
              {team?.name ?? 'Team'}
            </Chip>
          </MenuTrigger>
          <MenuContent>
            <MenuLabel>Spend counts toward</MenuLabel>
            {offered.teams.map(({ slug, name }) => (
              <MenuCheckItem key={slug} checked={slug === team?.slug} hint={slug === offered.defaultTeam ? 'default' : undefined} onSelect={() => onPick({ team: slug })}>
                {name}
              </MenuCheckItem>
            ))}
          </MenuContent>
        </Menu>
      )}
    </>
  )
}
