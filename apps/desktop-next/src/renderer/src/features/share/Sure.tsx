import { useState } from 'react'
import { Button, type ButtonProps } from '@/ui'

/** Confirm in place before ending a link or removing a reader. */
export function Sure({ label, of, detail, run, busy, disabled, size, variant }: {
  label: string
  of?: string
  detail?: string
  run(): Promise<void>
  busy: boolean
  disabled: boolean
  size?: ButtonProps['size']
  variant?: ButtonProps['variant']
}) {
  const [asks, setAsks] = useState(false)
  const [back, setBack] = useState(false)
  if (!asks || busy)
    return (
      <Button size={size} variant={variant} autoFocus={back} loading={busy} disabled={disabled} aria-label={of && `${label} ${of}`} onClick={() => setAsks(true)}>
        {label}
      </Button>
    )
  return (
    // The words come first: a second press in a hurry lands on nothing.
    <span role="group" aria-label={of ? `${label} ${of}` : label} className="flex min-w-0 flex-wrap items-center justify-end gap-2">
      <span className="min-w-0 text-xs break-words text-muted-foreground">{detail ?? 'The link stops working.'}</span>
      <span className="flex gap-2">
        <Button autoFocus size={size} variant="ghost" onClick={() => (setBack(true), setAsks(false))}>
          Cancel
        </Button>
        <Button size={size} variant="danger" disabled={disabled} onClick={() => (setBack(false), setAsks(false), void run())}>
          {label}
        </Button>
      </span>
    </span>
  )
}
