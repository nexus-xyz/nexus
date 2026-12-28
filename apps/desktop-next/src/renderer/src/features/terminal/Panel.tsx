import type { CSSProperties } from 'react'
import { Maximize2, Minimize2, X } from 'lucide-react'
import { focusComposer, focusEditor, isIde } from '@/models/ide'
import { keyCaps } from '@/models/keys'
import { heightIn, hidePanel, maximizePanel, resetPanel, resizePanel, settlePanel, usePanel, usePanelDrag, useWindowHeight } from '@/models/workbench/panel'
import { useSidebarOver } from '@/models/settings'
import { platform } from '@/services/platform'
import { cn } from '@/lib/cn'
import { IconButton } from '@/ui'
import { Edge } from './Edge'
import type { TerminalPanelProps } from './TerminalPanel'
import { Terminals } from './Terminals'

/** What is over the page and under it is not its room: the title bar, the page's own bar, the ground. */
const AROUND = { tiny: 52, app: 84, browser: 56 }

export function closePanel(place: string) {
  hidePanel(place)
  if (isIde(place)) focusEditor()
  else focusComposer()
}

export function Panel({ place, bar }: TerminalPanelProps) {
  const { show, height } = usePanel(place)
  const dragged = usePanelDrag()
  const room = useWindowHeight() - AROUND[useSidebarOver() ? 'tiny' : platform().has.ownTitleBar ? 'app' : 'browser']
  const large = show === 'maximized'
  const tall = heightIn(room, dragged ?? height)
  return (
    <section
      aria-label="Terminal"
      data-terminals
      className={cn('relative flex min-w-0 flex-col', large ? 'min-h-0 flex-1' : 'shrink-0 border-t border-border')}
      style={{ height: large ? undefined : tall, '--bar-lead': large ? (bar?.lead ?? '0px') : '0px', '--bar-trail': large ? (bar?.trail ?? '0px') : '0px' } as CSSProperties}
    >
      {!large && <Edge height={tall} onResize={(next) => resizePanel(place, heightIn(room, next))} onSettle={settlePanel} onReset={() => resetPanel(place)} />}
      <Terminals
        key={place}
        session={place}
        titleBar={large && !!bar}
        trailing={
          <>
            <IconButton icon={large ? Minimize2 : Maximize2} label={large ? 'Restore the terminal' : 'Maximize the terminal'} shortcut={keyCaps('Ctrl+Shift+`')} onClick={() => maximizePanel(place)} />
            <IconButton icon={X} label="Hide the terminal" shortcut={keyCaps('Ctrl+`')} onClick={() => closePanel(place)} />
          </>
        }
      />
    </section>
  )
}
