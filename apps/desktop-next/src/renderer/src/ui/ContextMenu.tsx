import * as M from '@radix-ui/react-context-menu'
import { Check, ChevronRight } from 'lucide-react'
import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { MenuFill } from './Highlight'
import { Icon, type IconType } from './Icon'
import { Comes, useAhead } from './Comes'
import { useCover } from './cover'
import { Keys } from './Keys'
import type { MenuItemProps } from './Menu'
import { AfterCloseProvider, useAfterClose, useSelect } from './afterClose'
import { usePortalContainer } from './portal'
import { menuContent, menuItem, menuSeparator } from './menuStyles'

// A right-click menu. Same look and items as Menu.
//   <ContextMenu content={<><ContextMenuItem>…</ContextMenuItem></>}><Row/></ContextMenu>

export function ContextMenu({ children, content }: { children: ReactNode; content: ReactNode }) {
  const container = usePortalContainer()
  const { keep, onCloseAutoFocus } = useAfterClose()
  useAhead(content)
  const { modal, lay, stay, back } = useCover()
  return (
    <M.Root modal={modal}>
      <M.Trigger asChild>{children}</M.Trigger>
      <M.Portal container={container}>
        <M.Content
          ref={lay}
          onFocusOutside={stay}
          onCloseAutoFocus={(event) => {
            onCloseAutoFocus(event)
            if (!event.defaultPrevented) back()
          }}
          collisionPadding={12} className={cn(menuContent)}>
          <MenuFill />
          <AfterCloseProvider value={keep}>
            <Comes>{content}</Comes>
          </AfterCloseProvider>
        </M.Content>
      </M.Portal>
    </M.Root>
  )
}

export function ContextMenuItem({ children, icon, hint, keys, destructive, disabled, movesFocus, onSelect }: MenuItemProps) {
  const select = useSelect(onSelect, movesFocus)
  return (
    <M.Item disabled={disabled} onSelect={select} className={cn(menuItem, destructive && 'text-destructive!')}>
      {icon && <Icon icon={icon} className={destructive ? undefined : 'text-icon'} />}
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {hint && <span className="text-xs text-faint tabular-nums">{hint}</span>}
      {keys && <Keys quiet caps={keys} />}
    </M.Item>
  )
}

/** A choice that shows a check when on, as `MenuCheckItem`. */
export function ContextMenuCheckItem({ children, checked, hint, onSelect }: { children: ReactNode; checked: boolean; hint?: string; onSelect(): void }) {
  return (
    <M.CheckboxItem checked={checked} onSelect={onSelect} className={menuItem}>
      <span className="min-w-0 flex-1 truncate">{children}</span>
      {hint && <span className="shrink-0 text-xs text-muted-foreground">{hint}</span>}
      <span className="flex size-4 shrink-0 items-center justify-center">
        <M.ItemIndicator>
          <Icon icon={Check} />
        </M.ItemIndicator>
      </span>
    </M.CheckboxItem>
  )
}

/** A row that opens more rows beside it. Goes in the menu as any other row. */
export function ContextMenuSub({ label, icon, children }: { label: string; icon?: IconType; children: ReactNode }) {
  const container = usePortalContainer()
  useAhead(children)
  return (
    <M.Sub>
      <M.SubTrigger className={menuItem}>
        {icon && <Icon icon={icon} className="text-icon" />}
        <span className="min-w-0 flex-1 truncate">{label}</span>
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

export const ContextMenuSeparator = () => <M.Separator className={menuSeparator} />
