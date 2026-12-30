import { HatGlasses } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { keyCaps } from '@/models/keys'
import { useIncognito } from '@/models/incognito'
import { IconButton } from '@/ui'
import { SAYS } from './rules'
import { SHORTCUT, toggleIncognito } from './turn'
import './incognito.css'

/** The button at the top right of New session. A screen reader hears each change, from the button or the keyboard. */
export function IncognitoToggle({ must }: { must: boolean }) {
  const on = useIncognito((s) => s.on)
  const [said, setSaid] = useState('')
  const was = useRef(on)
  useEffect(() => {
    if (was.current !== on) setSaid(on ? SAYS.on : SAYS.off)
    was.current = on
  }, [on])
  return (
    <>
      <IconButton
        icon={HatGlasses}
        label={must ? 'Your organization makes every chat incognito' : SAYS.title}
        shortcut={must ? undefined : keyCaps(SHORTCUT)}
        aria-pressed={on}
        active={on}
        disabled={must}
        onClick={(event) => toggleIncognito(event.currentTarget)}
        side="left"
      />
      <span role="status" aria-live="polite" className="sr-only">
        {said}
      </span>
    </>
  )
}
