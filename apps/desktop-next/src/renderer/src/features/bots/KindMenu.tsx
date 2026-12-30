import type { ReactNode } from 'react'
import { CalendarClock } from 'lucide-react'
import { serviceIcon } from '@/features/service-icon'
import { type IconType, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { type AddKind, KINDS } from './rules/triggers'

export const KIND_ICONS: Record<string, IconType> = { time: CalendarClock, schedule: CalendarClock, github: serviceIcon('github'), slack: serviceIcon('slack'), linear: serviceIcon('linear') }

/** What can wake a bot. */
export function AddMenu({ onPick, children }: { onPick(kind: AddKind): void; children: ReactNode }) {
  return (
    <Menu>
      <MenuTrigger asChild>{children}</MenuTrigger>
      <MenuContent align="end" className="w-64">
        {Object.entries(KINDS).map(([kind, { label, detail }]) => (
          <MenuItem key={kind} icon={KIND_ICONS[kind]} detail={detail} movesFocus onSelect={() => onPick(kind as AddKind)}>
            {label}
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  )
}
