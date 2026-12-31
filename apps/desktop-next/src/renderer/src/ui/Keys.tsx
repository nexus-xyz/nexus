import { ArrowBigUp, ArrowDown, ArrowLeft, ArrowRight, ArrowUp, ChevronUp, Command, CornerDownLeft, Delete, Option } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from './Icon'

// The keys of a shortcut, drawn: a sign typed as a letter looks different in each font. `caps` is what
// `keyCaps('Mod+Shift+N')` gives.

/** What stands for the hidden part of a key, and its last letters. */
export const KeyEnd = ({ last4 }: { last4: string }) => (
  <span className="whitespace-nowrap">
    <span className="sr-only">ending in </span>
    <span aria-hidden className="mr-1 inline-flex gap-0.5 align-middle">
      {[0, 1, 2].map((at) => (
        <span key={at} className="size-1 rounded-full bg-current" />
      ))}
    </span>
    {last4}
  </span>
)

/** The keys of a shortcut, one by one: `keyCaps('Mod+N')`. */
export type Caps = readonly string[]

const SIGNS: Record<string, [IconType, string]> = {
  '⌘': [Command, 'Command'],
  '⇧': [ArrowBigUp, 'Shift'],
  '⌥': [Option, 'Option'],
  '⌃': [ChevronUp, 'Control'],
  '↵': [CornerDownLeft, 'Enter'],
  Backspace: [Delete, 'Backspace'],
  ArrowUp: [ArrowUp, 'Up'],
  ArrowDown: [ArrowDown, 'Down'],
  ArrowLeft: [ArrowLeft, 'Left'],
  ArrowRight: [ArrowRight, 'Right'],
}

/** `quiet`: no caps around them, for a hint beside a name. A phone has no keys to press, so none is there. `small`: in a line of small words. */
export function Keys({ caps, quiet, small, className }: { caps: Caps; quiet?: boolean; small?: boolean; className?: string }) {
  return (
    <span className={cn('inline-flex shrink-0 items-center', quiet ? 'gap-0.5 text-faint phone:hidden' : 'gap-1 text-foreground', className)}>
      {caps.map((cap, at) => {
        const sign = SIGNS[cap]
        return (
          <kbd key={at} className={cn('inline-flex items-center justify-center font-sans text-xs', quiet ? 'h-5 min-w-3.5' : cn('bg-key font-medium shadow-key', small ? 'h-5 min-w-5 rounded-xs px-1' : 'h-6 min-w-6 rounded-sm px-1.5'))}>
            {sign ? (
              <>
                <Icon icon={sign[0]} size={small ? 12 : 14} />
                <span className="sr-only">{sign[1]}</span>
              </>
            ) : (
              cap
            )}
          </kbd>
        )
      })}
    </span>
  )
}
