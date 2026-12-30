import { useRef } from 'react'
import { X } from 'lucide-react'
import { dropStashed, restoreStashed, type Stashed } from '@/models/drafts'
import { IconButton, Popover, PopoverAnchor, PopoverContent, PopoverTrigger } from '@/ui'
import type { StashProps } from './Stash'

/** The drafts the person parked with Mod+S. Click or Enter brings one back, Delete removes it. */
export function StashList({ drafts, draft, open, onOpenChange }: StashProps & { drafts: readonly Stashed[] }) {
  const button = useRef<HTMLButtonElement>(null)
  const remove = (id: string) => {
    if (drafts.length === 1) onOpenChange(false)
    dropStashed(id)
  }
  // In line with its button, and clear of the whole message box: Send and the microphone stay in reach.
  const place = useRef({
    getBoundingClientRect() {
      const at = button.current!.getBoundingClientRect()
      const box = button.current!.closest('[data-shell]')?.getBoundingClientRect() ?? at
      return new DOMRect(at.x, box.y, at.width, box.height)
    },
  })
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverAnchor virtualRef={place} />
      <PopoverTrigger asChild>
        <button ref={button} type="button" aria-label={`Saved drafts (${drafts.length})`} className="transition-state press focus-ring h-7 rounded-control px-2 text-xs text-muted-foreground hover:bg-hover hover:text-foreground">
          {drafts.length === 1 ? '1 draft' : `${drafts.length} drafts`}
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-96 p-1.5">
        <ul
          aria-label="Saved drafts"
          className="scroll-y max-h-72"
          onKeyDown={(e) => {
            if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
            e.preventDefault()
            const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('[data-row]')]
            const at = rows.findIndex((row) => row.parentElement!.contains(e.target as Node))
            rows[(at + (e.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length]?.focus()
          }}
        >
          {drafts.map(({ id, text }) => (
            <li key={id} className="group/stash flex items-center min-h-8 gap-1 rounded-control pr-1 focus-within:bg-hover hover:bg-hover has-[[data-row]:focus-visible]:outline-2 has-[[data-row]:focus-visible]:-outline-offset-2 has-[[data-row]:focus-visible]:outline-focus">
              <button
                type="button"
                data-row
                onClick={() => (restoreStashed(draft, id), onOpenChange(false))}
                onKeyDown={(e) => (e.key === 'Delete' || e.key === 'Backspace') && remove(id)}
                className="min-w-0 flex-1 fade-end px-2 py-1.5 text-left outline-none"
              >
                {text.trim().split('\n')[0]}
              </button>
              <IconButton icon={X} label="Delete draft" size="sm" onClick={() => remove(id)} />
            </li>
          ))}
        </ul>
      </PopoverContent>
    </Popover>
  )
}
