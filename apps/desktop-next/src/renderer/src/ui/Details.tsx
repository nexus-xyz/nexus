import { useState } from 'react'

/** The raw words of an error, for whoever asks. */
export function Details({ text }: { text: string }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="focus-ring ml-2 rounded-sm text-xs text-muted-foreground hover:text-foreground">
        {open ? 'Hide details' : 'Show details'}
      </button>
      {open && <pre className="selectable mt-1.5 max-h-40 overflow-auto rounded-sm border border-border bg-well px-3 py-2 font-mono text-xs whitespace-pre-wrap break-all text-muted-foreground">{text}</pre>}
    </>
  )
}
