import { Search } from 'lucide-react'
import { forwardRef, type InputHTMLAttributes, type ReactNode, type TextareaHTMLAttributes } from 'react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { TextBox } from './TextBox'

// Text fields: `field` fill, a control ring that darkens on hover, and a soft one around the field the cursor is in.

const field =
  'transition-state w-full rounded-control bg-field px-2.5 text-sm text-foreground pointer-coarse:text-md/5 ring-1 ring-ring-control ring-inset placeholder:text-faint hover:ring-ring-control-hover focus:shadow-field focus:ring-ring-field focus:outline-none disabled:opacity-50 aria-invalid:ring-destructive'

/** `unit`: a sign that stands in the field before what is typed, such as `$`. The label says it in words. */
export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & { unit?: string }>(function Input({ className, unit, ...rest }, ref) {
  const input = <input ref={ref} className={cn(field, 'selectable h-8 phone:h-11', unit && 'pl-5.5!', className)} {...rest} />
  if (!unit) return input
  return (
    <span className="relative block">
      {input}
      <span aria-hidden className="pointer-events-none absolute inset-y-0 left-2.5 flex items-center text-sm text-muted-foreground">
        {unit}
      </span>
    </span>
  )
})

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaHTMLAttributes<HTMLTextAreaElement> & { value?: string }>(function Textarea({ className, ...rest }, ref) {
  return <TextBox ref={ref} className={cn(field, 'selectable min-h-20 resize-y py-2', className)} {...rest} />
})

/** The search of a page or a list, pressed into the surface. `trailing`: the key that goes to it, a count. */
export const SearchField = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement> & { trailing?: ReactNode }>(function SearchField({ trailing, className, ...rest }, ref) {
  return (
    <label className={cn('transition-state flex h-8 phone:h-11 cursor-text items-center gap-2 rounded-control bg-sunk px-2.5 text-icon shadow-sunk focus-within:bg-field focus-within:text-foreground focus-within:shadow-field focus-within:ring-1 focus-within:ring-ring-field focus-within:ring-inset', className)}>
      <Icon icon={Search} size={15} />
      <input ref={ref} type="text" autoComplete="off" spellCheck={false} className="selectable h-full min-w-0 flex-1 bg-transparent text-sm text-foreground outline-none placeholder:text-faint pointer-coarse:text-md" {...rest} />
      {trailing}
    </label>
  )
})

/** An error takes the place of the hint below the field. */
export function FieldLabel({ label, hint, error, children }: { label: string; hint?: string; error?: string; children: React.ReactNode }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="text-sm font-medium text-foreground">{label}</span>
      {children}
      {error ? <span role="alert" className="text-xs text-destructive">{error}</span> : hint && <span className="text-xs text-muted-foreground">{hint}</span>}
    </label>
  )
}
