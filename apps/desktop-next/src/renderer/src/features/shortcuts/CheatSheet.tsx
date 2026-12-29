import { keyCaps } from '@/models/keys'
import type { OverlayProps } from '@/models/registry'
import { commands } from '@/models/registry'
import { Dialog, Keys } from '@/ui'
import { AREAS, areaOf, listedShortcut } from './shown'

/** Every shortcut on one sheet, in the groups of Settings. */
export function CheatSheet({ close }: OverlayProps<'shortcuts'>) {
  // A command that a layout hides keeps its shortcut, so the sheet lists it too.
  const listed = commands.useEvery().filter((command) => command.keys && listedShortcut(command))
  const groups = AREAS.map((area) => [area, listed.filter((command) => areaOf(command) === area)] as const).filter(([, list]) => list.length)
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Keyboard shortcuts" className="w-[min(760px,calc(100vw-32px))]">
      <div className="scroll-y max-h-[60vh] columns-2 gap-8 text-sm max-[700px]:columns-1">
        {groups.map(([group, list]) => (
          <section key={group} className="mb-4 break-inside-avoid">
            <h3 className="mb-1 text-xs font-medium text-faint">{group}</h3>
            {list.map((command) => (
              <div key={command.id} className="flex h-7 items-center justify-between gap-3">
                <span className="truncate">{command.label}</span>
                <Keys quiet caps={command.id === 'session.jump1' ? [...keyCaps(command.keys!).slice(0, -1), '1 to 9'] : keyCaps(command.keys!)} />
              </div>
            ))}
          </section>
        ))}
      </div>
    </Dialog>
  )
}
