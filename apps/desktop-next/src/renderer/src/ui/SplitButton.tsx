import { ChevronDown } from 'lucide-react'
import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { Button, type ButtonProps } from './Button'
import { Menu, MenuContent, MenuTrigger } from './Menu'

/** A button with its other ways in a menu beside it. Without `menu` it is a plain button. */
export function SplitButton({ menu, more, className, ...button }: ButtonProps & { /** `MenuItem`s. */ menu?: ReactNode; /** What the menu's button is called. */ more: string }) {
  if (!menu) return <Button {...button} className={className} />
  const { variant = 'secondary', size, disabled, loading } = button
  return (
    <span className={cn('inline-flex shrink-0', className)}>
      <Button {...button} className="rounded-r-none!" />
      <Menu>
        <MenuTrigger asChild>
          <Button variant={variant} size={size} disabled={disabled || loading} aria-label={more} className={cn('-ml-px rounded-l-none! px-1.5!', variant === 'primary' && 'ml-0! border-l border-primary-foreground/20')}>
            <Icon icon={ChevronDown} size={14} />
          </Button>
        </MenuTrigger>
        <MenuContent align="end" side="top">
          {menu}
        </MenuContent>
      </Menu>
    </span>
  )
}
