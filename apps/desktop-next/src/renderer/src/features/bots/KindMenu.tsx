import type { ReactNode } from 'react'
import { CalendarClock, GitBranch, Hash, type LucideIcon, SquareKanban } from 'lucide-react'
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { type AddKind, KINDS } from './rules/triggers'

export const KIND_ICONS: Record<string, LucideIcon> = { time: CalendarClock, schedule: CalendarClock, github: GitBranch, slack: Hash, linear: SquareKanban }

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
