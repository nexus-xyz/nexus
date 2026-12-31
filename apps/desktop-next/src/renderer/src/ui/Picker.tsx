import { Check, Search } from 'lucide-react'
import { type ComponentProps, forwardRef, type HTMLAttributes, type InputHTMLAttributes, type PointerEventHandler, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Highlight } from './Highlight'
import { Icon, type IconType } from './Icon'

// The parts of what is searched and picked from: the model picker, the palette, a menu with a search. The keys belong to
// the picker: it says which row is `active`, for the mouse (onPointerMove) and the arrows alike.

/** The search on top of a picker: an icon, the words and a hairline under it, from edge to edge. No box. */
export const SearchRow = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & { icon?: IconType; trailing?: ReactNode; large?: boolean }>(function SearchRow({ icon = Search, trailing, large, className, ...rest }, ref) {
  return (
    <div className={cn('flex shrink-0 items-center gap-2.5 border-b border-border px-3.5', large ? 'h-12' : 'h-10 phone:h-12', className)}>
      <Icon icon={icon} size={16} className="text-icon" />
      <input ref={ref} type="text" autoComplete="off" spellCheck={false} className={cn('selectable h-full min-w-0 flex-1 bg-transparent text-foreground outline-none placeholder:text-faint', large ? 'text-base' : 'text-sm', 'pointer-coarse:text-md')} {...rest} />
      {trailing}
    </div>
  )
})

/**
 * The rows of a picker. The fill of the active one slides from row to row. `resting`: of two lists side by side, the one
 * that the keys and the pointer are not on. Its fill goes quiet.
 */
export const PickerList = forwardRef<HTMLDivElement, HTMLAttributes<HTMLDivElement> & { resting?: boolean }>(function PickerList({ resting, className, children, ...rest }, ref) {
  return (
    <div ref={ref} role="listbox" className={cn('scroll-y relative isolate flex min-h-0 scroll-p-1.5 flex-col p-1.5', className)} {...rest}>
      <Highlight of="[data-active]" look={resting ? 'rounded-control bg-hover' : undefined} className="highlight-quick" />
      {children}
    </div>
  )
})

export interface PickerRowProps extends Omit<ComponentProps<'button'>, 'children'> {
  /** What stands for it: an agent's mark, a folder. 16 px. */
  mark?: ReactNode
  label: ReactNode
  /** Only what the label does not say, such as "Needs access". */
  detail?: ReactNode
  /** Small marks at the end, before the check. */
  trailing?: ReactNode
  /** A small button for the row itself, such as Pin. It shows on the active row, in the place of `trailing`; for a finger always, after it. */
  action?: ReactNode
  /** The one that is picked. */
  checked?: boolean
  /** The one that the keys or the pointer are on. */
  active?: boolean
}

export function PickerRow({ mark, label, detail, trailing, action, checked, active, className, onPointerMove, ...rest }: PickerRowProps) {
  const row = (
    <button
      type="button"
      role="option"
      tabIndex={-1}
      aria-selected={!!checked}
      onPointerMove={action ? undefined : onPointerMove}
      data-active={active || undefined}
      className={cn('flex w-full shrink-0 items-center gap-2.5 rounded-control px-2 text-left text-sm text-foreground outline-none select-none disabled:opacity-45 aria-disabled:text-muted-foreground', detail ? 'min-h-11 py-1' : 'min-h-8 phone:min-h-11', className)}
      {...rest}
    >
      {mark && <span className="flex size-4 shrink-0 items-center justify-center text-icon">{mark}</span>}
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="fade-end">{label}</span>
        {detail && <span className="fade-end text-xs text-muted-foreground">{detail}</span>}
      </span>
      {/* With an action, its place is always there: a long label ends before it. */}
      {(trailing || action) && <span className={cn('flex shrink-0 items-center gap-1.5 text-xs text-faint', !!action && 'transition-state min-w-[22px] finger:mr-[18px] finger:min-w-0 finger:opacity-100!', !!action && active && 'opacity-0')}>{trailing}</span>}
      {/* Its place is always there, so the marks before it line up from row to row. */}
      <span className="flex size-4 shrink-0 items-center justify-center">{checked && <Icon icon={Check} />}</span>
    </button>
  )
  if (!action) return row
  return (
    <div className="relative shrink-0" onPointerMove={onPointerMove as unknown as PointerEventHandler<HTMLDivElement>}>
      {row}
      <span className={cn('transition-state absolute top-1/2 right-7 flex -translate-y-1/2 focus-within:opacity-100 finger:opacity-100', !active && 'opacity-0')}>{action}</span>
    </div>
  )
}

/** The words over a group of rows. */
export const PickerLabel = ({ children, className }: { children: ReactNode; className?: string }) => <div className={cn('px-2 pt-2 pb-1 text-xs text-faint first-of-type:pt-1', className)}>{children}</div>
