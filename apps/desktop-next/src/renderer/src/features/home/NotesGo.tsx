import type { Going } from '@/models/sessions/cloudNotes'
import { navigate } from '@/models/navigation'
import { Button, Pill, Pills } from '@/ui'

/** Said before the start: what of this computer goes along to the cloud. */
export function NotesGo({ count, leftOut }: Going) {
  return (
    <Pills className="mt-2">
      <Pill role="status">
        {count === 1 ? '1 note goes to the cloud' : `${count} notes go to the cloud`}
        {leftOut > 0 && (leftOut === 1 ? ", 1 doesn't fit" : `, ${leftOut} don't fit`)}
        <Button size="sm" variant="ghost" onClick={() => navigate('settings', { section: 'shared-memory' })}>
          See notes
        </Button>
      </Pill>
    </Pills>
  )
}
