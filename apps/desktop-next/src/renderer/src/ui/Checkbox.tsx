import { Check, Minus } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'

export interface CheckboxProps {
  checked: boolean | 'indeterminate'
  onCheckedChange(checked: boolean): void
  disabled?: boolean
  label?: string
  className?: string
}

/** Our own, not Radix's: the sidebar needs it with the first load, and Radix's brings what a form of a web page needs. */
export function Checkbox({ checked, onCheckedChange, disabled, label, className }: CheckboxProps) {
  const state = checked === 'indeterminate' ? checked : checked ? 'checked' : 'unchecked'
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked === 'indeterminate' ? 'mixed' : checked}
      data-state={state}
      disabled={disabled}
      aria-label={label}
      onClick={() => onCheckedChange(checked !== true)}
      // Space ticks a box. Enter does not.
      onKeyDown={(e) => e.key === 'Enter' && e.preventDefault()}
      className={cn(
        'transition-state touch flex size-4 shrink-0 items-center justify-center rounded-xs bg-field ring-1 ring-track ring-inset hover:ring-grip data-[state=checked]:bg-primary data-[state=checked]:ring-transparent data-[state=indeterminate]:bg-primary data-[state=indeterminate]:ring-transparent disabled:opacity-50',
        className,
      )}
    >
      {/* The tick pops under the hand that made it. One that was there when the page opened just stands there. */}
      {checked && (
        <span className="pointer-events-none text-primary-foreground [button:is(:hover,:focus)>&]:animate-pop">
          <Icon icon={checked === 'indeterminate' ? Minus : Check} size={12} />
        </span>
      )}
    </button>
  )
}
