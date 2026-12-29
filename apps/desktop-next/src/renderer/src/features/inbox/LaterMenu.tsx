import { AlarmClock } from 'lucide-react'
import type { ReactNode } from 'react'
import { snoozePresets, wakeText } from '@/models/snooze'
import { now } from '@/services/core'
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { later } from './act'
import type { Card } from './cards'

/** Puts a card away until one of the usual times. `children`: the button. */
export function LaterMenu({ card, children, onPut }: { card: Card; children: ReactNode; onPut?(): void }) {
  const at = now()
  return (
    <Menu>
      <MenuTrigger asChild>{children}</MenuTrigger>
      <MenuContent align="end">
        {snoozePresets(at).map((one) => (
          <MenuItem
            key={one.label}
            icon={AlarmClock}
            hint={wakeText(one.at, at)}
            onSelect={() => {
              void later(card, one.at)
              onPut?.()
            }}
          >
            {one.label}
          </MenuItem>
        ))}
      </MenuContent>
    </Menu>
  )
}
