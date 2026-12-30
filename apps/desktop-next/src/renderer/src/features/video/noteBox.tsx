import { useLayoutEffect, type RefObject } from 'react'
import type { NoteTarget } from '@/models/film/notes'
import { saveWriting, useWritingNote } from '@/models/film/notesWrite'
import { failed } from '@/models/notices'
import { Popover, PopoverAnchor, PopoverContent } from '@/ui'
import { NoteBox } from './notes'

export function NoteAt({ session, target, root, onClose }: { session: string; target: NoteTarget; root: RefObject<HTMLDivElement | null>; onClose(): void }) {
  const area = target.area
  const anchor = {
    getBoundingClientRect() {
      const place = root.current?.querySelector(area ? '[data-film-place]' : '[data-playhead]')
      const rect = place?.getBoundingClientRect() ?? new DOMRect()
      return area ? new DOMRect(rect.x + area.x * rect.width, rect.y + area.y * rect.height, area.width * rect.width, area.height * rect.height) : rect
    },
  }
  const props = { session, onClose }
  const writing = useWritingNote((all) => !!all[session])
  useLayoutEffect(() => {
    if (!writing) onClose()
  }, [writing, onClose])
  return (
    <Popover open onOpenChange={(open) => !open && onClose()}>
      <PopoverAnchor virtualRef={{ current: anchor }} />
      <PopoverContent side={area ? 'bottom' : 'top'} align="center" className="w-72 p-2"
        // Words written here must not miss the next message. Cancel and Escape still drop them.
        onInteractOutside={() => void saveWriting(session).catch(failed("Couldn't save the video note"))}>
        <NoteBox {...props} />
      </PopoverContent>
    </Popover>
  )
}
