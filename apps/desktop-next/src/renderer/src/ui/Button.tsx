import { Slot } from '@radix-ui/react-slot'
import { forwardRef, type ButtonHTMLAttributes } from 'react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from './Icon'
import type { Caps } from './Keys'
import { Spinner } from './Spinner'
import { Tooltip } from './Tooltip'
import { Turning } from './Turning'

// Buttons. A press shows in their fill; the ring of tokens.css shows for the keyboard.

export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger'
export type ButtonSize = 'sm' | 'md'

const variants: Record<ButtonVariant, string> = {
  primary: 'bg-primary text-primary-foreground shadow-solid hover:opacity-88 active:opacity-80',
  secondary: 'bg-control text-foreground shadow-raised hover:bg-control-hover active:bg-control-pressed',
  ghost: 'bg-transparent text-foreground hover:bg-hover active:bg-pressed',
  danger: 'bg-destructive-fill text-white shadow-solid hover:opacity-88 active:opacity-80',
}
const sizes: Record<ButtonSize, string> = {
  sm: 'touch h-7 phone:h-9 gap-1.5 rounded-sm px-2.5 text-sm',
  md: 'h-8 phone:h-11 phone:px-4 gap-1.5 rounded-control px-3 text-sm',
}

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant
  size?: ButtonSize
  icon?: IconType
  loading?: boolean
  asChild?: boolean
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = 'secondary', size = 'md', icon, loading, asChild, className, children, disabled, ...rest },
  ref,
) {
  const Comp = asChild ? Slot : 'button'
  return (
    <Comp
      ref={ref}
      type={asChild ? undefined : (rest.type ?? 'button')}
      disabled={disabled || loading}
      className={cn(
        'transition-state press inline-flex shrink-0 items-center justify-center font-medium whitespace-nowrap select-none disabled:pointer-events-none disabled:opacity-50',
        variants[variant],
        sizes[size],
        className,
      )}
      {...rest}
    >
      {asChild ? (
        children
      ) : (
        <>
          {loading ? <Spinner size={14} className="text-current!" /> : icon && <Icon icon={icon} size={15} />}
          {children}
        </>
      )}
    </Comp>
  )
})

/** A small button in a row: drawn at 22 px, pressed at 24. The clear edge is part of the button, and the margin takes it back, so rows stay as they are. */
export const smallHit = 'size-6 -m-px rounded-[7px] border border-transparent bg-clip-padding focus-visible:outline-offset-0'

export interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'children'> {
  icon: IconType
  /** Accessible name and tooltip text. Required: an icon alone says nothing to a screen reader. */
  label: string
  shortcut?: Caps
  /** Where its label goes: beside a row, not over the next one. */
  side?: 'top' | 'right' | 'bottom' | 'left'
  /** 22 (small, inside rows) or 28 (bars and toolbars). */
  size?: 'sm' | 'md'
  active?: boolean
  /** Its icon turns: it reads again. */
  busy?: boolean
  tooltip?: boolean
  /** A quiet circle, filled: the one thing at the start of the message box. */
  round?: boolean
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon, label, shortcut, side, size = 'md', active, busy, tooltip = true, round, className, ...rest },
  ref,
) {
  const drawn = <Icon icon={icon} size={size === 'sm' ? 14 : 16} />
  const button = (
    <button
      ref={ref}
      type="button"
      aria-label={label}
      className={cn(
        'transition-state press inline-flex shrink-0 items-center justify-center text-icon hover:text-foreground active:bg-pressed data-[state=open]:bg-selected data-[state=open]:text-foreground disabled:pointer-events-none disabled:opacity-40',
        round ? 'rounded-full bg-hover hover:bg-selected' : 'rounded-sm hover:bg-hover',
        size === 'sm' ? cn('touch phone:size-8', smallHit) : 'touch size-7 phone:size-10',
        active && 'bg-selected text-foreground',
        className,
      )}
      {...rest}
    >
      {busy ? <Turning>{drawn}</Turning> : drawn}
    </button>
  )
  return tooltip ? (
    <Tooltip label={label} shortcut={shortcut} side={side}>
      {button}
    </Tooltip>
  ) : (
    button
  )
})
