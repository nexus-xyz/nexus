import { ChevronDown } from 'lucide-react'
import type { ComponentProps, ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { Button, type ButtonProps } from './Button'
import { Menu, MenuContent, MenuTrigger } from './Menu'

type Props = ButtonProps &
  Pick<ComponentProps<typeof MenuContent>, 'side' | 'align'> & {
    /** No shadow, on the ground of a row. */
    flat?: boolean
    /** `MenuItem`s. */
    menu?: ReactNode
    /** What the menu's button is called. */
    more: string
  }

/** A button with its other ways in a menu beside it. Without `menu` it is a plain button. */
export function SplitButton({ menu, more, flat, className, align = 'end', side = 'top', ...button }: Props) {
  if (!menu) return <Button {...button} className={cn(flat && 'shadow-none!', className)} />
  const { variant = 'secondary', size, disabled, loading } = button
  return (
    <span className={cn('inline-flex shrink-0', className)}>
      <Button {...button} className={cn('rounded-r-none!', flat && 'shadow-none!')} />
      <Menu>
        <MenuTrigger asChild>
          <Button
            variant={variant}
            size={size}
            disabled={disabled || loading}
            aria-label={more}
            className={cn('-ml-px rounded-l-none! px-1.5!', flat && 'shadow-none!', variant === 'primary' && 'ml-0! border-l border-primary-foreground/15')}
          >
            <Icon icon={ChevronDown} size={14} />
          </Button>
        </MenuTrigger>
        <MenuContent align={align} side={side}>
          {menu}
        </MenuContent>
      </Menu>
    </span>
  )
}
