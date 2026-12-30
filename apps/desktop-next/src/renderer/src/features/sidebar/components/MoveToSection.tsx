import { Check, LayoutList, Plus } from 'lucide-react'
import { fileSessions, useArrangement } from '@/models/sessions'
import type { OverlayProps } from '@/models/registry'
import { Dialog, Icon, ListRow } from '@/ui'
import { newSection } from '../sections'

/** Files a session under one of the person's sections, or out of them. */
export function MoveToSection({ session, close }: OverlayProps<'move-to-section'>) {
  const sections = useArrangement((s) => s.sections)
  const file = (section: string | undefined) => {
    fileSessions([session], section)
    close()
  }
  const current = useArrangement((s) => s.inSection[session])
  return (
    <Dialog open onOpenChange={(shut) => !shut && close()} title="Move to section">
      <div className="scroll-y flex max-h-64 flex-col gap-px">
        {sections.map(({ id, name }) => (
          <ListRow key={id} icon={LayoutList} label={name} selected={id === current} trailing={id === current && <Icon icon={Check} />} onClick={() => file(id)} />
        ))}
        {current && <ListRow label="No section" onClick={() => file(undefined)} />}
        <ListRow icon={Plus} label="New section" onClick={() => file(newSection())} />
      </div>
    </Dialog>
  )
}
