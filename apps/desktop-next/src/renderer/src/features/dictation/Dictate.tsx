import { ChevronDown, Mic, MicOff } from 'lucide-react'
import { Suspense, useEffect, useRef, useState } from 'react'
import { NeedsAccount } from '@/features/needs-account'
import { useSignedIn } from '@/models/account'
import { keyCaps } from '@/models/keys'
import { useMicrophone } from '@/models/microphone'
import { failed } from '@/models/notices'
import { commands, idle, part } from '@/models/registry'
import { platform } from '@/services/platform'
import { cn } from '@/lib/cn'
import { Icon, IconButton, Menu, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Tooltip } from '@/ui'
import { Morph } from './Morph'
import { busy, useDictation } from './state'

const Listening = part(() => import('./Listening').then((m) => m.Listening))
const Noted = part(() => import('./Listening').then((m) => m.Noted))
const Microphones = part(() => import('./Microphones').then((m) => m.Microphones))
const run = () => import('./run')

/** The box that a button of it is in, and the text it writes: a message box, or a sent message that is being changed. */
const placeOf = (button: Element) => button.closest('[data-bottom-bar]') ?? boxOf(button)
const boxOf = (button: Element) => button.closest('[data-box]')?.parentElement ?? button.closest('[data-drop-zone]') ?? button.closest('[data-bottom-bar]')

/**
 * The microphone of a message box, with the list of microphones beside it. While it listens, the voice's
 * level takes its place. `field` names the box: the draft it writes. `starts`: the box
 * was opened to speak into.
 */
export function Dictate({ field, disabled, starts }: { field: string; disabled?: boolean; starts?: boolean }) {
  const place = useRef<HTMLSpanElement>(null)
  const account = useSignedIn()
  const [asked, setAsked] = useState(false)
  const chosen = useMicrophone((s) => s.chosen)
  const listens = useDictation((s) => s.field === field && busy(s))
  const refused = useDictation((s) => s.field === field && s.phase === 'refused')
  const noted = useDictation((s) => s.field === field && !!s.note)
  const open = useDictation((s) => s.menu === field)
  // The box goes away, or its view does: what is said then would land out of sight.
  useEffect(() => () => void (useDictation.getState().field === field && void run().then((m) => m.cancel(field))), [field])

  const toggle = () => {
    const area = boxOf(place.current!)?.querySelector('textarea')
    void run().then((m) => (busy(useDictation.getState()) && useDictation.getState().field === field ? m.stop() : area?.isConnected && m.start(field, area)), failed("Couldn't start dictation"))
  }
  // eslint-disable-next-line react-hooks/exhaustive-deps -- once, as the box opens
  useEffect(() => void (starts && toggle()), [])
  // Only for who can dictate here. In a browser the list takes no time.
  useEffect(() => void (account && platform().has.desktop && idle().then(() => import('./Microphones')).then((m) => m.lookAhead(), () => {})), [account])
  if (!account)
    return (
      <Popover open={asked} onOpenChange={setAsked}>
        <PopoverTrigger asChild>
          <IconButton icon={Mic} label="Dictate" disabled={disabled} className="rounded-tool! text-muted-foreground" />
        </PopoverTrigger>
        <PopoverContent align="end" side="top" className="w-80 p-0">
          <NeedsAccount what="voice" look="plain" onClose={() => setAsked(false)} />
        </PopoverContent>
      </Popover>
    )
  return (
    <span ref={place} data-dictates={field} className="flex shrink-0 items-center">
      <Morph of={listens}>
        {listens ? (
          // Without a place of its own to wait in, the whole view would hide while this loads, and the box lose its cursor.
          <Suspense fallback={<span className="h-7 w-47 shrink-0" />}>
            <Listening onStop={toggle} />
          </Suspense>
        ) : (
          // The arrow sits right after the microphone, 2 px clear of the fill the microphone has under the pointer.
          <span className={cn('flex items-center rounded-control', open && 'bg-pressed')}>
            <IconButton
              data-morph
              icon={refused ? MicOff : Mic}
              label={chosen ? `Dictate · ${chosen.name}` : 'Dictate'}
              shortcut={keysOfToggle()}
              disabled={disabled}
              className={cn('rounded-tool! text-muted-foreground', refused && 'text-destructive!')}
              onClick={toggle}
            />
            <Menu open={open} onOpenChange={(menu) => useDictation.setState({ menu: menu ? field : undefined })}>
              <Tooltip label="Choose a microphone">
                <MenuTrigger asChild>
                  <button type="button" aria-label="Choose a microphone" disabled={disabled} className="transition-state flex h-7 w-4 shrink-0 items-center justify-center rounded-sm text-faint hover:text-strong disabled:opacity-40 data-[state=open]:text-foreground">
                    <Icon icon={ChevronDown} size={12} className={cn('transition-state', open && 'rotate-180')} />
                  </button>
                </MenuTrigger>
              </Tooltip>
              <Suspense>{open && <Microphones />}</Suspense>
            </Menu>
          </span>
        )}
      </Morph>
      <Suspense>{noted && <Noted within={() => placeOf(place.current!)} />}</Suspense>
    </span>
  )
}

const keysOfToggle = () => {
  const keys = commands.get('dictation.toggle')?.keys
  return keys ? keyCaps(keys) : undefined
}
