import * as S from '@radix-ui/react-select'
import { Check, ChevronsUpDown } from 'lucide-react'
import { cn } from '@/lib/cn'
import { stayWhereTheyAre } from './afterClose'
import { MenuFill } from './Highlight'
import { Icon } from './Icon'
import { usePortalContainer } from './portal'
import { menuContent, menuItem } from './menuStyles'

export interface SelectOption<V extends string> {
  value: V
  label: string
  disabled?: boolean
}

export interface SelectProps<V extends string> {
  value: V | undefined
  onValueChange(value: V): void
  options: SelectOption<V>[]
  placeholder?: string
  label?: string
  className?: string
  disabled?: boolean
}

export function Select<V extends string>({ value, onValueChange, options, placeholder, label, className, disabled }: SelectProps<V>) {
  const container = usePortalContainer()
  return (
    <S.Root value={value} onValueChange={(v) => onValueChange(v as V)} disabled={disabled}>
      <S.Trigger
        aria-label={label}
        className={cn(
          'transition-state inline-flex h-8 phone:h-11 min-w-40 items-center justify-between gap-2 rounded-control bg-control px-2.5 text-sm text-foreground shadow-raised hover:bg-control-hover data-[placeholder]:text-faint disabled:opacity-50 [&>span:first-child]:truncate',
          className,
        )}
      >
        <S.Value placeholder={placeholder} />
        <S.Icon>
          <Icon icon={ChevronsUpDown} size={13} className="text-icon" />
        </S.Icon>
      </S.Trigger>
      <S.Portal container={container}>
        <S.Content onCloseAutoFocus={stayWhereTheyAre} position="popper" sideOffset={6} collisionPadding={12} className={cn(menuContent, 'max-w-80 min-w-[var(--radix-select-trigger-width)]')}>
          <S.Viewport className="isolate">
            <MenuFill />
            {options.map((o) => (
              <S.Item key={o.value} value={o.value} disabled={o.disabled} className={menuItem}>
                <span className="min-w-0 truncate">
                  <S.ItemText>{o.label}</S.ItemText>
                </span>
                <S.ItemIndicator className="ml-auto shrink-0">
                  <Icon icon={Check} size={14} />
                </S.ItemIndicator>
              </S.Item>
            ))}
          </S.Viewport>
        </S.Content>
      </S.Portal>
    </S.Root>
  )
}
