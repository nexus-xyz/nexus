import { ArrowLeft, ArrowRight, PanelLeft, Search, SquarePen } from 'lucide-react'
import type { ComponentProps } from 'react'
import { keyCaps } from '@/models/keys'
import { hasOwnBack, useNavigation, useRoute } from '@/models/navigation'
import { commands } from '@/models/registry'
import { usePhone } from '@/models/settings'
import { cn } from '@/lib/cn'
import { AnimatedList, IconButton } from '@/ui'

// The buttons about the window: the sidebar, the search, Back and Forward.

/** The room that they take in a view's bar. */
export const BUTTONS = 128
/** On a phone each has 44 px for a finger, and only those that do something are there. */
export const PHONE_BUTTON = 44
/** Forward is there once there is somewhere to go. */
export const FORWARD = 30

interface Shown {
  sidebar: boolean
  /** In the IDE the first button is about the files. */
  files?: boolean
}

function Command({ id, name, ...props }: { id: string; name?: string } & Pick<ComponentProps<typeof IconButton>, 'icon' | 'disabled' | 'side' | 'size'>) {
  const { keys, run, label } = commands.get(id)!
  return <IconButton {...props} label={name ?? label} shortcut={keys ? keyCaps(keys) : undefined} onClick={run} />
}
const foldName = ({ sidebar, files }: Shown) => (files !== undefined ? (files ? 'Hide files' : 'Show files') : sidebar ? 'Hide sidebar' : 'Show sidebar')

/** In the title bar. `own`: the window has no title bar of the system, so the page draws it. `tiny`: over the view's own bar, where a browser's sidebar lies over them, with Back and Forward at the
 *  far end of its head. `width`: the sidebar's. */
export function WindowButtons({ lead, width, tiny, own, ...shown }: Shown & { lead: number; width: string; tiny: boolean; own: boolean }) {
  const back = useNavigation((s) => s.back.length > 0)
  const ownBack = useNavigation((s) => hasOwnBack(s.route))
  const forward = useNavigation((s) => s.forward.length > 0)
  const { sidebar } = shown
  const inCard = tiny && sidebar && !own
  // A phone's browser has a Back of its own: this one is there once it goes somewhere.
  const phone = usePhone()
  const home = useRoute().name === 'home'
  return (
    <div className={cn('slide-panel no-drag absolute left-3 phone:left-1', tiny && !own ? 'top-4 phone:top-2.5' : 'top-1', sidebar || !tiny ? 'z-30' : 'slides-out z-10', inCard && 'translate-x-2')} style={{ marginLeft: lead }}>
      <AnimatedList className="flex h-7 items-center gap-0.5 phone:h-10 phone:gap-1" style={inCard ? { width: `calc(${width} - 22px)` } : undefined}>
        <Command key="fold" id="sidebar.toggle" icon={PanelLeft} name={foldName(shown)} />
        {/* On a phone it is over the sidebar's list, and New session is there on each page but its own. */}
        {(!phone || sidebar) && <Command key="search" id="palette.open" icon={Search} />}
        {tiny && !sidebar && !(phone && home) && <Command key="new" id="session.new" icon={SquarePen} />}
        {inCard && <span key="room" className="flex-1" />}
        {(phone ? back && !ownBack : true) && <Command key="back" id="nav.back" icon={ArrowLeft} disabled={!back} />}
        {(forward || (sidebar && !phone) || !tiny) && <Command key="forward" id="nav.forward" icon={ArrowRight} disabled={!forward} />}
      </AnimatedList>
    </div>
  )
}

/** In a browser, at the head of the rail: no title bar is there to hold them, and the browser has its own Back and Forward. */
export const RailButtons = (shown: Shown) => (
  <>
    <Command id="sidebar.toggle" icon={PanelLeft} name={foldName(shown)} side="right" />
    <Command id="palette.open" icon={Search} side="right" />
  </>
)
