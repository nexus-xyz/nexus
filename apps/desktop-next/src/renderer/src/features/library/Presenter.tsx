import { useEffect, useEffectEvent, useState } from 'react'
import { createPortal } from 'react-dom'
import { Button } from '@/ui'
import { elapsed, slideFor, slideUrl } from './presenting'

/** The deck as it shows, and how to move it. */
export interface Deck {
  names: readonly string[]
  /** What to say at each. */
  notes: readonly string[]
  /** The slide that shows, from 0. */
  at: number
  go(to: number): void
}

/** The page's styles, in a window that has none. */
function dress({ document: to }: Window, title: string) {
  to.title = title
  to.head.replaceChildren()
  for (const one of document.querySelectorAll('link[rel=stylesheet], style')) {
    const copy = one.cloneNode(true) as HTMLElement
    if (one instanceof HTMLLinkElement) copy.setAttribute('href', one.href)
    to.head.append(copy)
  }
  to.documentElement.dataset.theme = 'dark'
  to.documentElement.lang = 'en'
}

const useNow = (win: Window | null, onGone: () => void) => {
  const [now, setNow] = useState(Date.now)
  const gone = useEffectEvent(onGone)
  useEffect(() => {
    // A window does not tell when the person closes it.
    const timer = setInterval(() => (win?.closed ? gone() : setNow(Date.now())), 1_000)
    return () => clearInterval(timer)
  }, [win])
  return now
}

/**
 * What a speaker sees while the deck shows elsewhere: the slide, the next one, the notes and the time. It has a window
 * of its own. Where the browser refused one (`window`: null) it covers the app. The deck decides which slide it is.
 * `name`: another one is another text of the deck, with a new `url`.
 */
export function Presenter({ window: win, title, deck, name, url, onClose }: { window: Window | null; title: string; deck: Deck; name: string; url(): Promise<string>; onClose(): void }) {
  const [began, setBegan] = useState(Date.now)
  const now = useNow(win, onClose)
  const [address, setAddress] = useState('')
  const read = useEffectEvent(url)
  useEffect(() => {
    let over = false
    void read().then(
      (next) => over || setAddress(next),
      () => {},
    )
    return () => void (over = true)
  }, [name])
  const close = useEffectEvent(onClose)
  const key = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return
    const onButton = (event.target as Element | null)?.tagName === 'BUTTON' && (event.key === ' ' || event.key === 'Enter')
    const to = onButton ? undefined : slideFor(event.key, event.shiftKey, deck.at, deck.names.length)
    if (!win && event.key === 'Escape') onClose()
    else if (to !== undefined) deck.go(to)
    else return
    event.preventDefault()
    event.stopPropagation()
  })
  useEffect(() => {
    const at = win ?? window
    if (win) dress(win, `Presenter · ${title}`)
    const press = (event: Event) => key(event as KeyboardEvent)
    at.addEventListener('keydown', press, true)
    // With the app's window goes its speaker's.
    const leave = () => win?.close()
    window.addEventListener('pagehide', leave)
    const focus = () => close()
    win?.addEventListener('pagehide', focus)
    return () => {
      at.removeEventListener('keydown', press, true)
      window.removeEventListener('pagehide', leave)
      win?.removeEventListener('pagehide', focus)
      win?.close()
    }
  }, [win, title])

  const { names, notes, at, go } = deck
  const last = at >= names.length - 1
  return createPortal(
    <div role={win ? undefined : 'dialog'} aria-label="Presenter view" className="no-drag scheme-dark fixed inset-0 z-50 flex flex-col gap-4 bg-background p-5 text-foreground">
      <header className="flex items-center gap-5 max-sm:flex-wrap max-sm:gap-3">
        <h1 className="min-w-0 flex-1 truncate text-md font-medium max-sm:basis-full">{title}</h1>
        <p className="shrink-0 text-sm text-muted-foreground tabular-nums">
          {at + 1} of {names.length}
        </p>
        <time aria-label="Time now" className="shrink-0 text-xl tabular-nums max-sm:hidden">
          {new Date(now).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
        </time>
        <time aria-label="Time since the start" className="shrink-0 text-xl text-muted-foreground tabular-nums max-sm:flex-1">
          {elapsed(now - began)}
        </time>
        <Button onClick={() => setBegan(Date.now())}>Restart timer</Button>
        {!win && <Button onClick={onClose}>Close</Button>}
      </header>
      <div className="flex min-h-0 flex-1 gap-5 max-sm:flex-col">
        <Slide url={address} at={at} name={names[at] ?? ''} className="min-h-0 min-w-0 flex-[1.75]" />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-4">
          {last ? <p className="flex aspect-video shrink-0 items-center justify-center rounded-md bg-card text-sm text-muted-foreground max-sm:hidden">End of the deck</p> : <Slide url={address} at={at + 1} name={`Next: ${names[at + 1]}`} className="aspect-video shrink-0 max-sm:hidden" />}
          <p aria-live="polite" className={`scroll-y selectable min-h-0 flex-1 rounded-md bg-card p-4 whitespace-pre-line ${notes[at] ? 'text-lg' : 'text-sm text-muted-foreground'}`}>
            {notes[at] || 'No notes on this slide'}
          </p>
        </div>
      </div>
      <footer className="flex justify-center gap-2">
        <Button disabled={at <= 0} onClick={() => go(at - 1)}>
          Previous
        </Button>
        <Button disabled={last} onClick={() => go(at + 1)}>
          Next
        </Button>
      </footer>
    </div>,
    win?.document.body ?? document.body,
  )
}

/** One slide alone. Another one only changes the end of the address, so it does not load again. */
const Slide = ({ url, at, name, className }: { url: string; at: number; name: string; className: string }) => (
  <div className={`relative overflow-clip rounded-md bg-card ${className}`}>{url && <iframe title={name} src={slideUrl(url, at)} sandbox="allow-scripts" referrerPolicy="no-referrer" tabIndex={-1} className="pointer-events-none absolute inset-0 h-full w-full border-0" />}</div>
)
