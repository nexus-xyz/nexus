import { Cloud, Laptop } from 'lucide-react'
import type { Bot, RunsOn } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { platform } from '@/services/platform'
import { Icon, Segmented } from '@/ui'
import { placesFor, RUNS_ON_WORDS } from './rules/runsOn'

const ICONS = { cloud: Cloud, local: Laptop } as const

/** The places `owner`'s bot may run here. Only the cloud: there is nothing to pick. */
export function useRunsOnPlaces(owner: Bot['owner']) {
  const { features } = useAccess()
  return placesFor({ owner, desktop: platform().has.localEngine, served: features.localBotConversation === true })
}

/** Cloud or this computer, beside the model. Shown only where both are offered. */
export function RunsOnPicker({ owner, value, onChange }: { owner: Bot['owner']; value: RunsOn; onChange(runsOn: RunsOn): void }) {
  const places = useRunsOnPlaces(owner)
  if (places.length < 2) return null
  return (
    <Segmented
      size="sm"
      label="Runs on"
      value={value}
      onValueChange={(next) => next !== value && onChange(next)}
      options={places.map((place) => ({ value: place, label: <><Icon icon={ICONS[place]} size={14} />{RUNS_ON_WORDS[place]}</> }))}
    />
  )
}
