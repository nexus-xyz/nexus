import { Gauge } from '@/features/gauge'
import { Chip } from '@/features/composer'
import { modelName } from '@/lib/format'
import { useNexusModels, usePickNexusModel } from '@/models/nexus'
import { useSessionRow } from '@/models/sessions'
import { AgentMark, Menu, MenuCheckItem, MenuContent, MenuLabel, MenuTrigger } from '@/ui'

const PICKS = [
  { id: 'auto', name: 'Auto', hint: 'Nexus picks' },
  { id: 'fast', name: 'Fast', hint: 'The quickest you may use' },
  { id: 'best', name: 'Best', hint: 'The strongest you may use' },
]
/** The service names makers for people: "Anthropic". */
const markOf = (maker: string | undefined) => maker?.toLowerCase()

/** The model that Nexus answers with: Auto, Fast, Best or one of the organization's, for all sessions with it. Not there when nothing can be picked. */
export function NexusModelChip() {
  const offered = useNexusModels()
  const pickModel = usePickNexusModel()
  if (!offered) return null
  // The pick shows at once, and goes back when it could not be kept.
  const now = (pickModel.isPending && pickModel.variables) || offered.model
  const pick = PICKS.find(({ id }) => id === now)
  const model = offered.models.find(({ id }) => id === now)
  return (
    <Menu>
      <MenuTrigger asChild>
        <Chip aria-label={`Model: ${pick?.name ?? model?.name ?? modelName(now)}`} mark={<AgentMark of={pick ? 'nexus' : markOf(model?.maker)} size={14} />}>
          {pick?.name ?? model?.name ?? modelName(now)}
        </Chip>
      </MenuTrigger>
      <MenuContent className="w-80">
        <MenuLabel>Model for all Nexus sessions</MenuLabel>
        {PICKS.map(({ id, name, hint }) => (
          <MenuCheckItem key={id} checked={id === now} mark={<AgentMark of="nexus" />} hint={hint} onSelect={() => pickModel.mutate(id)}>
            {name}
          </MenuCheckItem>
        ))}
        {offered.models.map(({ id, name, maker }) => (
          <MenuCheckItem key={id} checked={id === now} mark={<AgentMark of={markOf(maker)} />} onSelect={() => pickModel.mutate(id)}>
            {name}
          </MenuCheckItem>
        ))}
      </MenuContent>
    </Menu>
  )
}

/** The model of Nexus's next answers, and what is left to pay with. */
export function NexusModel({ session }: { session: string }) {
  const row = useSessionRow(session)
  return (
    <>
      <NexusModelChip />
      <Gauge agent={null} session={{ via: 'gateway', costUsd: row?.details?.costUsd }} />
    </>
  )
}
