import { useState } from 'react'
import { Smile, SmilePlus } from 'lucide-react'
import { IconButton, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { EMOJI } from '../text'

/** A grid of emoji behind one button: to react, or to write one. */
export function EmojiPicker({ label, react, onPick }: { label: string; react?: boolean; onPick(name: string): void }) {
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton icon={react ? SmilePlus : Smile} label={label} size="sm" tooltip={false} />
      </PopoverTrigger>
      <PopoverContent align="end" className="w-64 p-2">
        <div role="group" aria-label="Emoji" className="grid grid-cols-8">
          {Object.entries(EMOJI).map(([name, shown]) => (
            <button
              key={name}
              type="button"
              aria-label={name.replaceAll('_', ' ')}
              className="flex size-7.5 items-center justify-center rounded-sm text-md hover:bg-hover"
              onClick={() => {
                setOpen(false)
                onPick(name)
              }}
            >
              {shown}
            </button>
          ))}
        </div>
      </PopoverContent>
    </Popover>
  )
}
