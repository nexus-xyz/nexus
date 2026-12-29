import * as M from '@radix-ui/react-dropdown-menu'
import { Check, ChevronRight } from 'lucide-react'
import { forwardRef, type ReactNode, useCallback, useContext } from 'react'
import { cn } from '@/lib/cn'
import { BoxSide, useBoxSide } from './clear'
import { Comes, useAhead } from './Comes'
import { InDialog, useCover } from './cover'
import { MenuFill } from './Highlight'
import { Icon, type IconType } from './Icon'
import { Keys, type Caps } from './Keys'
import { AfterCloseProvider, useAfterClose, useSelect } from './afterClose'
import { usePortalContainer } from './portal'
import { menuContent, menuItem, menuLabel, menuSeparator } from './menuStyles'

// A dropdown menu from a trigger. Keyboard, typeahead, focus return and Esc come from Radix.
//   <Menu><MenuTrigger asChild><IconButton .../></MenuTrigger><MenuContent>...items</MenuContent></Menu>

export const Menu = (props: M.DropdownMenuProps) => <M.Root {...props} modal={useContext(InDialog)} />
export const MenuTrigger = M.Trigger

export interface MenuContentProps {
  children: ReactNode
  align?: 'start' | 'center' | 'end'
  side?: 'top' | 'bottom' | 'left' | 'right'
  width?: number
  className?: string
}

export function MenuContent(props: MenuContentProps) {
  useAhead(props.children)
  const container = usePortalContainer()
  return (
    <M.Portal container={container}>
      <Panel {...props} />
    </M.Portal>
  )
}

const Panel = forwardRef<HTMLDivElement, MenuContentProps>(function Panel({ children, align = 'start', side = 'bottom', width, className, ...rest }, ref) {
  const { keep, onCloseAutoFocus } = useAfterClose()
  const box = useBoxSide()
  const { lay, stay, back } = useCover()
  const content = useCallback((element: HTMLDivElement | null) => {
    if (typeof ref === 'function') ref(element)
    else if (ref) ref.current = element
    return lay(element)
  }, [lay, ref])
  return (
      <M.Content
        ref={content}
        {...rest}
        onFocusOutside={stay}
        onCloseAutoFocus={(event) => {
          const content = event.currentTarget as HTMLElement
          onCloseAutoFocus(event)
          if (!event.defaultPrevented) back(document.getElementById(content.getAttribute('aria-labelledby') ?? ''))
        }}
        align={align} side={box.side ?? side} sideOffset={6} collisionPadding={12} className={cn(menuContent, className)} style={width ? { minWidth: width } : undefined}>
        <MenuFill />
        {box.mark}
        <AfterCloseProvider value={keep}>
          <BoxSide value={undefined}>
            <Comes>{children}</Comes>
          </BoxSide>
        </AfterCloseProvider>
      </M.Content>
  )
})

export interface MenuItemProps {
  children: ReactNode
  icon?: IconType
  detail?: ReactNode
  /** A few quiet words at its end. */
  hint?: string
  /** The shortcut that does the same: `keyCaps('Mod+N')`. */
  keys?: Caps
  disabled?: boolean
  destructive?: boolean
  /** Its `onSelect` puts the focus somewhere, such as in a field: it runs once the menu is gone. */
  movesFocus?: boolean
  onSelect?(): void
}

export function MenuItem({ children, icon, detail, hint, keys, disabled, destructive, movesFocus, onSelect }: MenuItemProps) {
  const select = useSelect(onSelect, movesFocus)
  return (
    <M.Item disabled={disabled} onSelect={select} className={cn(menuItem, !!detail && 'py-1.5', destructive && 'text-destructive!')}>
      <Label mark={icon && <Icon icon={icon} className={destructive ? 'text-destructive' : undefined} />} detail={detail}>
        {children}
      </Label>
      {hint && <span className="text-xs text-faint tabular-nums">{hint}</span>}
      {keys && <Keys quiet caps={keys} />}
    </M.Item>
  )
}

/** What stands for a row, its name, and under it what the name does not say. The mark is on the name's line. */
const Label = ({ mark, detail, children }: { mark?: ReactNode; detail?: ReactNode; children: ReactNode }) => (
  <>
    {mark && <span className={cn('flex size-4 shrink-0 items-center justify-center text-icon', !!detail && 'mt-px self-start')}>{mark}</span>}
    <span className="flex min-w-0 flex-1 flex-col">
      <span className="fade-end">{children}</span>
      {detail && <span className="text-xs text-pretty text-muted-foreground">{detail}</span>}
    </span>
  </>
)

/** A row that opens more rows beside it. Goes in the menu as any other row. */
export function MenuSub({ label, icon, children }: { label: string; icon?: IconType; children: ReactNode }) {
  const container = usePortalContainer()
  useAhead(children)
  return (
    <M.Sub>
      <M.SubTrigger className={menuItem}>
        {icon && <Icon icon={icon} className="text-icon" />}
        <span className="min-w-0 flex-1 fade-end">{label}</span>
        <Icon icon={ChevronRight} size={14} className="text-faint" />
      </M.SubTrigger>
      <M.Portal container={container}>
        <M.SubContent sideOffset={6} alignOffset={-5} collisionPadding={12} className={menuContent}>
          <MenuFill />
          <Comes>{children}</Comes>
        </M.SubContent>
      </M.Portal>
    </M.Sub>
  )
}

/** A choice that shows a check when on. Use a group of them for one-of-many (theme, model). */
export function MenuCheckItem({ children, checked, mark, detail, hint, disabled, onSelect }: { children: ReactNode; checked: boolean; mark?: ReactNode; detail?: ReactNode; hint?: string; disabled?: boolean; onSelect(): void }) {
  return (
    <M.CheckboxItem checked={checked} disabled={disabled} onSelect={onSelect} className={cn(menuItem, !!detail && 'py-1.5')}>
      <Label mark={mark} detail={detail}>
        {children}
      </Label>
      {hint && <span className="shrink-0 text-xs text-muted-foreground">{hint}</span>}
      {/* Its place is always there: the words of each row end at the same edge. */}
      <span className="flex size-4 shrink-0 items-center justify-center">
        <M.ItemIndicator>
          <Icon icon={Check} />
        </M.ItemIndicator>
      </span>
    </M.CheckboxItem>
  )
}

export const MenuLabel = ({ children }: { children: ReactNode }) => <M.Label className={menuLabel}>{children}</M.Label>
/** One of a few, as icons in one row beside its name. The menu stays open: the person sees what each one does. */
export function MenuPick<Value extends string>({ icon, label, value, options, onPick }: { icon: IconType; label: string; value: Value; options: readonly { value: Value; label: string; icon: IconType }[]; onPick(value: Value): void }) {
  return (
    <M.RadioGroup value={value} aria-label={label} className="flex min-h-8 items-center gap-0.5 pr-0.5 pl-2 text-sm select-none">
      <Icon icon={icon} className="mr-2 text-icon" />
      <span className="min-w-0 flex-1 fade-end">{label}</span>
      <span className="flex shrink-0 gap-0.5 rounded-control bg-sunk p-0.5 shadow-sunk">
        {options.map((one) => (
          <M.RadioItem
            key={one.value}
            value={one.value}
            aria-label={one.label}
            title={one.label}
            onSelect={(event) => {
              event.preventDefault()
              onPick(one.value)
            }}
            className="transition-state flex h-6 w-7 cursor-default items-center justify-center rounded-sm text-icon outline-none data-[highlighted]:bg-hover data-[highlighted]:text-foreground data-[state=checked]:bg-raised data-[state=checked]:shadow-raised data-[state=checked]:text-foreground"
          >
            <Icon icon={one.icon} size={14} />
          </M.RadioItem>
        ))}
      </span>
    </M.RadioGroup>
  )
}

export const MenuSeparator = () => <M.Separator className={menuSeparator} />
