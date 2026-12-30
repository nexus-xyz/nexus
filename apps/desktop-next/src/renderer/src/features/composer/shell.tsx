import { ArrowUp } from 'lucide-react'
import { createContext, type MouseEvent, type ReactNode, useContext } from 'react'
import { keyCaps } from '@/models/keys'
import { cn } from '@/lib/cn'
import { BoxSide, Icon, Tooltip } from '@/ui'

// What every message box is made of: one shell, the box on top, and a tray under it with the choices. The corners are
// concentric: 18 for the shell and the box, 14 for a choice in the tray (4 px in), 12 for the group at its end (6 px in), 10 for a button in that (2 px in).

/** On a phone each button of a box has room for a finger. */
const FINGER = 'phone:[&_button]:min-h-11 phone:[&_button]:min-w-11'
/** Under a finger the words are 16 px, or Safari zooms the page as they get the cursor. A hint stays on its one line. */
export const PHONE_FIELD = 'phone:text-[16px] phone:placeholder:truncate'

const Side = createContext<'top' | 'bottom'>('top')
/** Where all that opens from the box goes: up at the foot of a session, down in the middle of a new one. */
export const useTraySide = () => useContext(Side)
/** `when`: a box that moves from the middle to the foot stays the same one, with its cursor. */
export const OpensDown = ({ children, when = true }: { children: ReactNode; when?: boolean }) => <Side value={when ? 'bottom' : 'top'}>{children}</Side>

export const Shell = ({ children, className }: { children: ReactNode; className?: string }) => (
  <div data-shell className={cn('relative rounded-shell bg-tray shadow-composer ring-1 ring-ring-panel', className)}>
    <BoxSide value={useTraySide()}>{children}</BoxSide>
  </div>
)

/** Where the words go. A press anywhere on it is one on the field. */
export const Box = ({ children, onClick }: { children: ReactNode; onClick(event: MouseEvent<HTMLDivElement>): void }) => (
  <div data-box className="transition-state relative flex cursor-text flex-col rounded-shell bg-composer ring-1 ring-ring-composer focus-within:ring-ring-composer-focus" onClick={onClick}>
    {children}
  </div>
)

/** Left: where the message goes. Right: who answers and how. In a narrow box the words go before the icons do. */
export const Tray = ({ where, children, className }: { where?: ReactNode; children?: ReactNode; className?: string }) => (
  <div data-strip className={cn('relative flex min-h-9 items-center gap-1 p-1 [--radius-control:14px] @max-[420px]:flex-wrap', FINGER, className)}>
    <div className="flex min-w-0 items-center gap-1 @max-[420px]:flex-wrap">{where}</div>
    <div className="ml-auto flex min-w-0 shrink-0 items-center gap-1 @max-[420px]:shrink @max-[420px]:flex-wrap">{children}</div>
  </div>
)

/** The microphone, a call, Stop and Send, as one thing at the end of the box. */
export const Tools = ({ children, className }: { children: ReactNode; className?: string }) => <div className={cn('flex cursor-default items-center gap-0.5 rounded-md bg-hover p-0.5 empty:hidden phone:gap-0 phone:bg-transparent phone:p-0', FINGER, className)}>{children}</div>

const button = 'transition-state press flex size-7 shrink-0 items-center justify-center rounded-tool disabled:opacity-40'

/** Drawn at 36 px on a phone and pressed at 44: the clear edge is part of the button. */
const ROUND = 'phone:rounded-shell phone:border-4 phone:border-transparent phone:bg-clip-padding'

export const SendButton = ({ label = 'Send', shortcut = true, disabled, onClick }: { label?: string; shortcut?: boolean; disabled?: boolean; onClick(): void }) => (
  <Tooltip label={label} shortcut={shortcut ? keyCaps('Enter') : undefined}>
    <button type="button" aria-label="Send" disabled={disabled} onClick={onClick} className={cn(button, ROUND, 'bg-primary text-primary-foreground hover:opacity-88 active:opacity-72 disabled:bg-selected disabled:text-faint disabled:opacity-100')}>
      <Icon icon={ArrowUp} />
    </button>
  </Tooltip>
)

export const StopButton = ({ disabled, onClick }: { disabled?: boolean; onClick(): void }) => (
  <Tooltip label="Stop" shortcut={keyCaps('Escape')}>
    <button type="button" aria-label="Stop" disabled={disabled} onClick={onClick} className={cn(button, ROUND, 'bg-stop text-paper hover:opacity-88 active:opacity-72')}>
      <span aria-hidden className="size-2.5 rounded-xs bg-current" />
    </button>
  </Tooltip>
)
