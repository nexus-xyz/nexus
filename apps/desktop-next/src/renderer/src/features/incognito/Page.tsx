import { HatGlasses } from 'lucide-react'
import { type CSSProperties, type ReactNode, useLayoutEffect, useRef, useState } from 'react'
import { useIncognito } from '@/models/incognito'
import { Icon } from '@/ui'
import { factsOf, FOOTNOTE, SAYS, type Backend } from './rules'
import './incognito.css'

/**
 * New session while incognito is on: the page under it fills from the button, its box turns dashed, and what it brings
 * comes in after. `children` is the page itself.
 */
export function IncognitoPage({ offered, children }: { offered: boolean; children: ReactNode }) {
  const { on, turn, origin } = useIncognito()
  const shown = offered && on
  const veil = useRef<HTMLDivElement>(null)
  const [at, setAt] = useState<CSSProperties>()
  useLayoutEffect(() => {
    const box = veil.current?.getBoundingClientRect()
    if (!box || !origin) return
    const x = origin.x - box.left
    const y = origin.y - box.top
    setAt({ '--ox': `${x}px`, '--oy': `${y}px`, '--r': `${Math.hypot(Math.max(x, box.width - x), Math.max(y, box.height - y))}px` } as CSSProperties)
  }, [origin])
  return (
    <div data-incognito-page data-on={shown || undefined} className="contents">
      <div ref={veil} aria-hidden className="incognito-veil" data-on={shown || undefined} data-turn={turn} style={at} />
      {children}
    </div>
  )
}

/** In place of the greeting: what an incognito chat or session keeps, which is nothing. `chat`: a chat in Nexus's cloud. */
export function IncognitoHero({ backend, chat }: { backend: Backend; chat: boolean }) {
  return (
    <div className="mb-5 flex flex-col items-center gap-2 text-center">
      <span className="incognito-in" data-step="glyph">
        <Icon icon={HatGlasses} size={32} className="text-foreground" />
      </span>
      <h1 className="incognito-in text-lg text-foreground" data-step="title">
        {chat ? SAYS.title : SAYS.session}
      </h1>
      <ul className="flex flex-wrap justify-center gap-x-4 gap-y-1 text-sm text-muted-foreground">
        {factsOf(backend, chat).map((fact, nth) => (
          <li key={fact} className="incognito-in" data-step="fact" style={{ '--nth': nth } as CSSProperties}>
            {fact}
          </li>
        ))}
      </ul>
    </div>
  )
}

/** Under the box: who keeps what, for what runs it. */
export function IncognitoNote({ backend }: { backend: Backend }) {
  return (
    <p className="incognito-in mt-2 px-3 text-center text-xs text-faint" data-step="note">
      {FOOTNOTE[backend]}
    </p>
  )
}

/** In the chat's bar: this one is not saved. */
export function IncognitoPill() {
  return (
    <span className="incognito-in inline-flex h-6 items-center gap-1.5 rounded-full bg-muted px-2.5 text-xs text-muted-foreground" data-step="pill">
      <Icon icon={HatGlasses} size={13} />
      {SAYS.pill}
    </span>
  )
}
