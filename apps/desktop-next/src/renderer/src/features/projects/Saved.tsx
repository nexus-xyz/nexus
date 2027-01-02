import type { QueryKey } from '@tanstack/react-query'
import { useState } from 'react'
import { useSave } from '@/features/settings'
import { Input } from '@/ui'

export interface SavedProps {
  /** What the field is called for a screen reader. */
  field: string
  value: string
  placeholder?: string
  may: boolean
  /** An empty field is saved too. */
  empty?: boolean
  max?: number
  refresh: QueryKey[]
  className?: string
  onSave(value: string): Promise<unknown>
}

/** A field that saves on Enter and when it is left. Nothing typed, or Escape, keeps what was there. "Saved" shows beside it. */
export function useSaved({ field, value, placeholder, may, empty, max, refresh, className, onSave }: SavedProps) {
  // A blur saves only this field. Tab must still reach the next one while the request runs.
  const { save, busy, status } = useSave(...refresh)
  const [typed, setTyped] = useState<string>()
  const done = () => {
    const next = typed?.trim()
    setTyped(undefined)
    if (next !== undefined && next !== value && (next || empty)) void save(() => onSave(next))
  }
  const input = (
    <Input
      aria-label={field}
      disabled={!may || busy}
      value={typed ?? value}
      placeholder={placeholder}
      maxLength={max}
      className={className}
      onChange={(event) => setTyped(event.target.value)}
      onBlur={done}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing) return
        if (event.key === 'Enter') event.currentTarget.blur()
        if (event.key === 'Escape' && typed !== undefined) {
          event.stopPropagation()
          setTyped(undefined)
        }
      }}
    />
  )
  return { input, status }
}

/** A saved field under its name, as a form has it. */
export function StackedField({ label, hint, ...props }: SavedProps & { label: string; hint?: string }) {
  const { input, status } = useSaved({ ...props, className: 'w-full' })
  return (
    <div className="flex flex-col gap-1.5 py-3.5">
      <div className="flex flex-wrap items-center gap-x-2 text-sm">
        <span className="font-medium text-foreground">{label}</span>
        {status}
        {hint && <span className="ml-auto text-xs text-muted-foreground">{hint}</span>}
      </div>
      {input}
    </div>
  )
}
