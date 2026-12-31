import { Image } from 'lucide-react'
import { loadPart, part } from '@/models/registry'
import { usePhone } from '@/models/settings'
import { Icon, IconButton, Popover, PopoverContent, PopoverTrigger } from '@/ui'

const Picker = part(() => import('./Picker').then((m) => m.Picker))

/** In the corner of New session: what lies behind it. On a phone it is an icon in the bar, where it covers nothing. */
export function BackgroundButton() {
  const phone = usePhone()
  return (
    <Popover>
      <PopoverTrigger asChild>
        {phone ? <IconButton icon={Image} label="Background" tooltip={false} className="relative after:absolute after:-inset-2" onPointerEnter={() => void loadPart(Picker)} /> : <button type="button" onPointerEnter={() => void loadPart(Picker)} className="transition-state press absolute right-4 bottom-4 flex h-7 items-center gap-1.5 rounded-control bg-cover px-2.5 text-xs text-muted-foreground ring-1 ring-ring-control ring-inset hover:text-foreground hover:ring-ring-control-hover data-[state=open]:text-foreground">
          <Icon icon={Image} size={14} className="text-icon" />
          Background
        </button>}
      </PopoverTrigger>
      <PopoverContent side={phone ? 'bottom' : 'top'} align="end" className="w-[316px] p-2">
        <Picker />
      </PopoverContent>
    </Popover>
  )
}
