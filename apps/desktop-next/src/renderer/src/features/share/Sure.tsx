import { useState } from 'react'
import { Button, type ButtonProps } from '@/ui'

/** A press that ends a link: it can't be brought back, so it asks once, in its place. `of`: which one, for a reader. */
export function Sure({ label, of, run, busy, disabled, size }: { label: string; of?: string; run(): Promise<void>; busy: boolean; disabled: boolean; size?: ButtonProps['size'] }) {
  const [asks, setAsks] = useState(false)
  if (!asks || busy)
    return (
      <Button size={size} loading={busy} disabled={disabled} aria-label={of && `${label} ${of}`} onClick={() => setAsks(true)}>
        {label}
      </Button>
    )
  return (
    // The words come first: a second press in a hurry lands on nothing.
    <span role="group" aria-label={of ? `${label} ${of}` : label} className="flex flex-wrap items-center justify-end gap-2">
      <span className="text-xs text-muted-foreground">The link stops working.</span>
      <Button autoFocus size={size} variant="ghost" onClick={() => setAsks(false)}>
        Cancel
      </Button>
      <Button size={size} variant="danger" onClick={() => (setAsks(false), void run())}>
        {label}
      </Button>
    </span>
  )
}
