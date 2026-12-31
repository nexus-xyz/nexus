import { createContext, type KeyboardEvent, type MouseEvent, type ReactNode, type RefObject, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { Decision } from '@shared/nexus-kit/protocol/types'
import { type Answer, answerPrompt } from '@/models/sessions/answers'
import type { Prompt } from '@/models/sessions'
import { keyCaps } from '@/models/keys'
import { cn } from '@/lib/cn'
import { AgentMark, AgentTile, Button, Input, Keys } from '@/ui'
import { mayAllow, mayClick, type Shown, show, typing } from '../approval'
import { useSending } from '../sending'

export interface CardProps {
  session: string
  prompt: Prompt
  /** How many other prompts wait behind this one. */
  more: number
  agent?: string | null
}

interface Props {
  title: string
  fullTitle?: boolean
  /** Whose mark stands before the title. */
  agent?: string | null
  /** Its logo stands there too: the service that it is about. */
  logo?: ReactNode
  /** What it is about, in the words of the row that asks it. */
  about?: ReactNode
  /** Where it would happen, at the end of the title's line. */
  place?: string
  note?: ReactNode
  error?: string
  more?: number
  children: ReactNode
  footer: ReactNode
  /** The footer is one short button, and all there is to do: over the message box it stands beside the title. */
  beside?: boolean
  element?: RefObject<HTMLElement | null>
  onKeyDown?(event: KeyboardEvent): void
}

/**
 * The cards under it are part of a page that holds many (./Answer.tsx), with the ground of their own there. None takes
 * the focus as it comes, and what stands in the context goes under its title: where the question is from.
 */
export const OnPage = createContext<{ about: ReactNode } | undefined>(undefined)

/** The card is a row of the transcript: it has the picture of its call, and no ground of its own. */
export const InRow = createContext<{ picture: ReactNode } | undefined>(undefined)

/** The key that says yes, on the button for it. On a page with many cards it is for none of them, and a row stays quiet. */
export function YesKeys() {
  const [page, row] = [useContext(OnPage), useContext(InRow)]
  return page || row ? null : <Keys quiet caps={keyCaps('Mod+Enter')} className="text-current! opacity-80" />
}

/** A question over the composer. Its middle scrolls, so the answers stay in view however long it is. */
export function Card({ title, fullTitle, about, agent, logo, place, note, error, more = 0, children, footer, beside, element, onKeyDown }: Props) {
  const page = useContext(OnPage)
  const row = useContext(InRow)
  if (row)
    return (
      <section ref={element} role="group" tabIndex={-1} aria-label={title} onKeyDown={onKeyDown} className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-3 gap-y-1 rounded-md py-2 pr-2 pl-2.5 shadow-waits outline-none">
        <header className="flex items-start gap-3 py-1">
          <span className="flex h-5 shrink-0 items-center">{row.picture}</span>
          <h2 className="min-w-0 text-sm leading-5 break-words text-foreground">{about ?? title}</h2>
        </header>
        {/* Beside its title, and in a narrow window under all of it. */}
        <div className="flex items-center gap-1.5 self-start @max-[480px]:order-last @max-[480px]:col-span-2 @max-[480px]:justify-end @max-[480px]:pt-1">
          {note && <span className="mr-1 text-xs text-faint">{note}</span>}
          {footer}
        </div>
        <div className="col-span-2 -ml-0.5 flex max-h-[40vh] min-h-0 flex-col gap-1.5 empty:hidden [&>p]:pl-[30px]">{children}</div>
        {error && (
          <p role="alert" className="col-span-2 pl-7 text-sm text-destructive">
            {error}
          </p>
        )}
      </section>
    )
  if (page)
    return (
      <section ref={element} role="group" tabIndex={-1} aria-label={title} onKeyDown={onKeyDown} className="flex min-h-0 flex-1 flex-col gap-3 outline-none">
        <header className="flex items-start gap-3">
          <AgentTile of={agent} />
          <div className="min-w-0 flex-1">
            <h3 className={cn('text-base font-medium text-pretty break-words text-foreground', !fullTitle && 'line-clamp-3')}>{title}</h3>
            {page.about}
            {place && <p className="text-xs wrap-anywhere text-muted-foreground">{place}</p>}
          </div>
          {logo}
          {more > 0 && <span className="mt-0.5 shrink-0 text-xs text-faint tabular-nums">1 of {more + 1}</span>}
        </header>
        <div className="flex max-h-96 min-h-0 flex-col gap-3 pl-11 empty:hidden [[data-hide-agent-logos]_&]:pl-0">{children}</div>
        {error && (
          <p role="alert" className="pl-11 text-sm text-destructive [[data-hide-agent-logos]_&]:pl-0">
            {error}
          </p>
        )}
        <footer data-answers className="mt-auto flex flex-row-reverse flex-wrap-reverse items-center justify-end gap-2 pl-11 empty:hidden [[data-hide-agent-logos]_&]:pl-0">
          {note && <span className="mr-auto min-w-0 truncate text-xs phone:basis-full text-muted-foreground">{note}</span>}
          {footer}
        </footer>
      </section>
    )
  return (
    <section ref={element} role="group" tabIndex={-1} aria-label={title} onKeyDown={onKeyDown} className="animate-arrive outline-none flex max-h-[55vh] min-h-0 flex-col gap-3 rounded-lg bg-card p-3.5 shadow-asks">
      <header className="flex items-center gap-2">
        {agent ? <AgentMark of={agent} size={14} /> : <span className="size-2 shrink-0 rounded-full bg-waiting" />}
        {logo}
        <h2 className={cn('min-w-0 flex-1 font-medium break-words text-foreground', !fullTitle && 'line-clamp-2', beside && 'text-balance')}>{title}</h2>
        {more > 0 && <span className="text-xs text-faint">{more} more after this</span>}
        {place && <span className="shrink-0 text-xs text-muted-foreground">{place}</span>}
        {beside && footer}
      </header>
      {children}
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <footer className="@container/footer flex flex-wrap items-center justify-end gap-2 empty:hidden">
        {note && <span className="mr-auto min-w-0 truncate text-xs phone:basis-full text-muted-foreground">{note}</span>}
        {!beside && footer}
      </footer>
    </section>
  )
}

/** One answer goes out, whatever is pressed next. A failed one says why, and can be tried again. */
export function useAnswer(session: string, request: string) {
  const [sent, setSent] = useState(false)
  const [error, setError] = useState<string>()
  const busy = useRef(false)
  const sending = useSending(session)
  const run = async (send: () => Promise<string | undefined>) => {
    if (busy.current) return
    busy.current = true
    setSent(true)
    setError(undefined)
    const failed = await send()
    // Still here: it failed. The card of an answered prompt goes away when the server says so.
    if (failed) setError(failed)
    busy.current = false
    setSent(false)
  }
  const answer = (decision: Decision, more?: Answer) => run(() => answerPrompt(session, request, decision, more))
  return { sent, error, answer, run, sending }
}

/**
 * A new card takes the focus only when nothing has it. Never from the message box, not even an empty one: the next key
 * is meant for what the person was in.
 */
export function useArrive(element: RefObject<HTMLElement | null>, first: () => HTMLElement | null | undefined) {
  const page = useContext(OnPage)
  useEffect(() => {
    if (page) return
    // After the composer, which takes the focus when a session opens.
    const timer = setTimeout(() => {
      const focus = document.activeElement
      const free = !focus || focus === document.body
      if (free && !typing()) first()?.focus({ preventScroll: true })
    })
    return () => clearTimeout(timer)
    // Once, as it comes up.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
}

/**
 * The guard of a card that allows something. `whole`: all of its text was in view. No button of it ever gets the focus by
 * itself, so Enter or Space alone allows only for somebody who went to the button. Mod+Enter is the key for it.
 */
export function useGuard({ session, request, kind, whole, allow }: { session: string; request: string; kind: Shown['kind']; whole: boolean; allow(): void }) {
  const element = useRef<HTMLElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const card = useRef<Shown>(null)
  /** The rest came into view after the card did, so Allow came up under the pointer. */
  const late = useRef(false)

  useLayoutEffect(() => {
    const here = element.current!
    const shown: Shown = { session, request, kind, since: performance.now(), whole, element: here, allow }
    card.current = shown
    const hide = show(shown)
    return hide
    // One card for one request: what changes later is written below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [session, request, kind])

  useLayoutEffect(() => {
    const shown = card.current!
    if (whole && !shown.whole) {
      const now = performance.now()
      // Short text is whole at once, a render after the card: Allow is there from the start then.
      late.current = now - shown.since > 100
      shown.since = now
    }
    shown.whole = whole
    shown.allow = allow
  })

  useArrive(element, () => element.current?.querySelector<HTMLElement>('[data-request]'))

  return {
    element,
    /** For the button that allows. */
    allowing: {
      ref: button,
      onKeyDown: (event: KeyboardEvent) => {
        if ((event.key === 'Enter' || event.key === ' ') && !mayAllow(card.current!, undefined, event.repeat)) event.preventDefault()
      },
      onClick: (event: MouseEvent) => {
        // 0: a key. 2: the second click of a pair, whose first was for something else.
        if (!mayClick(card.current!.since) || ((event.detail !== 1 || late.current) && !mayAllow(card.current!))) return
        allow()
      },
    },
    /** Whether a key may answer now, for Enter in a reason. */
    armed: () => mayAllow({ since: card.current!.since, whole: true }),
    aimed: () => mayClick(card.current!.since),
  }
}

/** Says when all of a scrolling part was in view. It stays true for the same `content`. */
export function useWhole(region: RefObject<HTMLElement | null>, content: string): boolean {
  const [seen, setSeen] = useState<string>()
  useLayoutEffect(() => {
    const part = region.current
    if (!part) return
    const look = () => {
      if (part.clientHeight >= 16 && part.scrollTop + part.clientHeight >= part.scrollHeight - 2) setSeen(content)
    }
    look()
    const watch = new ResizeObserver(look)
    watch.observe(part)
    part.addEventListener('scroll', look, { passive: true })
    return () => {
      watch.disconnect()
      part.removeEventListener('scroll', look)
    }
  }, [region, content])
  return seen === content
}

/** "No", with words for the agent. Enter says it. */
export function Reason({ label, placeholder, disabled, armed, onSend }: { label: string; placeholder: string; disabled: boolean; armed(): boolean; onSend(words: string): void }) {
  const [words, setWords] = useState('')
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
    if (event.key === 'Enter') {
      event.preventDefault()
      event.stopPropagation()
      if (!event.shiftKey && !event.repeat && armed() && words.trim()) onSend(words.trim())
    }
  }
  return (
    <div className="flex gap-2">
      <Input aria-label={label} placeholder={placeholder} value={words} disabled={disabled} onChange={(e) => setWords(e.target.value)} onKeyDown={press} className="min-w-0 flex-1" />
      <Button disabled={disabled || !words.trim()} onClick={() => onSend(words.trim())}>
        {label}
      </Button>
    </div>
  )
}
