import { SlidersHorizontal } from 'lucide-react'
import type { ReactNode } from 'react'
import { part } from '@/models/registry'
import { IconButton, Popover, PopoverContent, PopoverTrigger } from '@/ui'

const Microphone = part(() => import('@/features/dictation/ChooseMicrophone').then((m) => m.ChooseMicrophone))

/** On a phone: what is chosen less often, one under the other. A desktop has it all in the line under the box. */
export const More = ({ children }: { children?: ReactNode }) => (
  <Popover>
    <PopoverTrigger asChild>
      <IconButton icon={SlidersHorizontal} label="More choices" tooltip={false} className="rounded-control!" />
    </PopoverTrigger>
    <PopoverContent side="top" className="flex w-64 flex-col p-1 [&_button]:h-11 [&_button]:w-full [&_button]:max-w-none [&_button]:justify-start [&_button]:px-3">
      {children}
      <Microphone />
    </PopoverContent>
  </Popover>
)
