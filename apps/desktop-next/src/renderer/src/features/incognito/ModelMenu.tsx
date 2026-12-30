import { useQuery } from '@tanstack/react-query'
import { ChevronDown, Lock } from 'lucide-react'
import { Chip } from '@/features/composer'
import { Icon, Menu, MenuCheckItem, MenuContent, MenuItem, MenuLabel, MenuSeparator, MenuTrigger } from '@/ui'
import { call } from '@/services/platform'
import { modelsFor, SAYS } from './rules'

/** The model of an incognito chat: only those whose host keeps nothing can be picked. */
export function ModelMenu({ value, onPick }: { value?: string; onPick(model: string): void }) {
  const models = useQuery({ queryKey: ['models'], queryFn: () => call('policy.models') }).data
  if (!models) return null
  const { open, locked } = modelsFor(models)
  const now = models.find((one) => one.id === value)
  return (
    <Menu>
      <MenuTrigger asChild>
        <Chip after={<Icon icon={ChevronDown} size={13} />}>{now?.name ?? 'Auto'}</Chip>
      </MenuTrigger>
      <MenuContent>
        <MenuLabel>Zero data retention</MenuLabel>
        {open.map((one) => (
          <MenuCheckItem key={one.id} checked={one.id === value} onSelect={() => onPick(one.id)}>
            {one.name}
          </MenuCheckItem>
        ))}
        {locked.length > 0 && (
          <>
            <MenuSeparator />
            <MenuLabel>Not in incognito</MenuLabel>
            {locked.map((one) => (
              <MenuItem key={one.id} icon={Lock} hint={SAYS.locked} disabled>
                {one.name}
              </MenuItem>
            ))}
          </>
        )}
      </MenuContent>
    </Menu>
  )
}
