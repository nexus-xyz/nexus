import * as S from '@radix-ui/react-switch'
import { cn } from '@/lib/cn'

export interface SwitchProps {
  checked: boolean
  onCheckedChange(checked: boolean): void
  disabled?: boolean
  label?: string
  className?: string
}

export function Switch({ checked, onCheckedChange, disabled, label, className }: SwitchProps) {
  return (
    <S.Root
      checked={checked}
      onCheckedChange={onCheckedChange}
      disabled={disabled}
      aria-label={label}
      className={cn('transition-state touch group/switch relative inline-flex h-5 w-9 shrink-0 items-center rounded-full bg-track shadow-sunk data-[state=checked]:bg-primary disabled:opacity-40', className)}
    >
      <S.Thumb className="slide-mark block h-4 w-5 translate-x-0.5 rounded-full bg-white shadow-knob data-[state=checked]:translate-x-3.5 data-[state=checked]:bg-primary-foreground" />
    </S.Root>
  )
}
