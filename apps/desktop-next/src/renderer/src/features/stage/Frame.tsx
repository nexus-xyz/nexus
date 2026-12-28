import { ArrowLeft, Check, CornerDownLeft } from 'lucide-react'
import { type FormEvent, type KeyboardEvent, type ReactNode, useEffect, useId, useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { Button, comeFrom, growFrom, Icon } from '@/ui'
import { useView } from './state'

export interface FrameProps {
  /** Something elsewhere is to happen: the mark breathes. */
  waits?: boolean
  title: string
  /** One quiet line. */
  children?: ReactNode
  /** What there is to answer. */
  body?: ReactNode
  back?: { label?: string; run(): void }
  /** The step is optional: goes on without it. */
  skip?: { label?: string; run(): void }
  /** The way on. Return does it, from anywhere in the step. `mark` stands before its words. */
  next?: { label: string; mark?: ReactNode; run(): void; busy?: boolean; disabled?: boolean }
  /** A second way, quiet, under the way on. */
  under?: ReactNode
  error?: ReactNode
  /** Which part of the place behind it shows: 0 is signing in, and each step has the next. */
  at?: number
  /** The steps of this first run by name, and which one this is. */
  steps?: { names: readonly string[]; now: number }
}

/** The card that went a moment ago: the next one grows from its size, and comes from the side it is on. */
let left: { height: number; at: number; when: number } | undefined

/** One step: a card with a title, a line, what there is to answer and the way on. Give each its own `key`. */
export function Frame({ waits, title, children, body, back, skip, next, under, error, at = 0, steps }: FrameProps) {
  useView(at, waits)
  const id = useId()
  const form = useRef<HTMLFormElement>(null)
  const inside = useRef<HTMLDivElement>(null)

  useLayoutEffect(() => {
    const card = form.current
    if (!card) return
    const was = left && performance.now() - left.when < 400 ? left : undefined
    left = undefined
    if (was) growFrom(card, was.height)
    const side = !was || was.at === at ? 0 : was.at < at ? 24 : -24
    comeFrom(inside.current!, side, side ? 0 : 6, 0.4)
    // The picked answer has the keys: arrows pick another, and Return goes on.
    if (!card.contains(document.activeElement)) (card.querySelector<HTMLElement>('input:checked, input:not([type=radio])') ?? card.querySelector<HTMLElement>('[type=submit]'))?.focus({ preventScroll: true })
    return () => void (left = { height: card.offsetHeight, at, when: performance.now() })
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, as it comes
  }, [])

  // The way on opens a little later where the step reads something first: then it has the keys, if nothing else took them.
  const opens = !!next && !next.disabled && !next.busy
  useEffect(() => {
    if (opens && (!document.activeElement || document.activeElement === document.body)) form.current?.querySelector<HTMLElement>('input:checked, [type=submit]')?.focus({ preventScroll: true })
  }, [opens])

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (next && !next.busy && !next.disabled) next.run()
  }
  // A door has one way on, as wide as its card. In the steps it keeps its place at the right.
  const alone = !back && !skip && !steps
  return (
    <>
    <form
      ref={form}
      aria-labelledby={`${id}t`}
      aria-describedby={children ? `${id}l` : undefined}
      onSubmit={submit}
      // A key that is held goes one step and not through all of them.
      onKeyDown={(event: KeyboardEvent) => event.key === 'Enter' && event.repeat && event.preventDefault()}
      className="floats w-full shrink-0 overflow-clip rounded-lg bg-menu shadow-pop ring-1 ring-ring-menu [interpolate-size:allow-keywords]"
    >
      <div ref={inside} className="flex flex-col gap-5 p-6 pt-12 [@media(max-height:600px)]:gap-3 [@media(max-height:600px)]:pt-9">
        <div>
          <h1 id={`${id}t`} className="text-lg font-medium text-balance text-strong">
            {title}
          </h1>
          {children && (
            <p id={`${id}l`} className="mt-0.5 text-sm text-pretty text-muted-foreground">
              {children}
            </p>
          )}
        </div>
        {body}
        {error && (
          <p role="alert" className="animate-arrive text-sm text-pretty text-destructive">
            {error}
          </p>
        )}
        {(back || skip || next || under) && (
          // Always in reach: in a small window the answers scroll behind it.
          <div className="sticky bottom-0 -mx-6 -mb-6 flex flex-col gap-1.5 bg-menu px-6 pb-6 [@media(max-height:600px)]:pb-3">
            <div className="relative flex items-center justify-between gap-2">
              {back && (
                <Button variant="ghost" icon={ArrowLeft} className="-ml-2 text-muted-foreground" onClick={back.run}>
                  {back.label ?? 'Back'}
                </Button>
              )}
              <div className={cn('ml-auto flex items-center gap-1', alone && 'w-full')}>
                {skip && (
                  <Button variant="ghost" className="text-muted-foreground" onClick={skip.run}>
                    {skip.label ?? 'Skip'}
                  </Button>
                )}
                {next && (
                  <Button type="submit" variant="primary" className={alone ? 'h-10 w-full' : 'h-8 pr-1.5'} loading={next.busy} disabled={next.disabled}>
                    {!next.busy && next.mark}
                    <span className="fade-end max-w-60">{next.label}</span>
                    {!next.busy && !next.mark && (
                      <span aria-hidden className="ml-1 flex size-5 items-center justify-center rounded-xs bg-primary-foreground/18">
                        <Icon icon={CornerDownLeft} size={12} />
                      </span>
                    )}
                  </Button>
                )}
              </div>
            </div>
            {under}
          </div>
        )}
      </div>
    </form>
    {/* Under the card, where no button can run into them. */}
    {steps && <Marks {...steps} />}
    </>
  )
}

function Marks({ names, now }: { names: readonly string[]; now: number }) {
  return (
    <ol aria-label="Steps" className="mt-3 flex shrink-0 items-center gap-2 rounded-full bg-menu px-2.5 py-2 shadow-raised">
      {names.map((name, one) => (
        <li key={name} aria-current={one === now ? 'step' : undefined} className={cn('transition-state size-1.5 rounded-full', one === now ? 'bg-foreground' : one < now ? 'bg-faint' : 'bg-track')}>
          <span className="sr-only">{name}</span>
        </li>
      ))}
    </ol>
  )
}

export interface ChoiceProps {
  /** The group it is one of. */
  name: string
  icon: ReactNode
  label: string
  detail?: ReactNode
  picked: boolean
  onPick(): void
  disabled?: boolean
}

/** One of a few answers: a press or the arrows pick it. As the picked one of a track in settings, it lies on top. */
export function Choice({ name, icon, label, detail, picked, onPick, disabled }: ChoiceProps) {
  return (
    <label
      className={cn(
        'transition-state flex min-w-0 shrink-0 items-center gap-3 rounded-control px-3 py-2 has-focus-visible:outline-2 has-focus-visible:-outline-offset-1 has-focus-visible:outline-focus',
        picked ? 'bg-control shadow-raised' : !disabled && 'hover:bg-hover',
        disabled && 'opacity-60',
      )}
    >
      <input type="radio" name={name} className="sr-only" checked={picked} disabled={disabled} onChange={onPick} />
      <span aria-hidden className="flex size-5 shrink-0 items-center justify-center text-icon">
        {icon}
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-sm font-medium text-foreground">{label}</span>
        {detail && <span className="truncate text-xs text-muted-foreground">{detail}</span>}
      </span>
      <Icon icon={Check} size={15} className={cn('transition-state shrink-0 text-foreground', !picked && 'opacity-0')} />
    </label>
  )
}
/** Only this list scrolls: it is as high as the window leaves room for. `less`: something stands over it. */
export const Choices = ({ label, less, children }: { label: string; less?: boolean; children: ReactNode }) => (
  <div role="radiogroup" aria-label={label} className={cn('scroll-y flex flex-col gap-0.5 rounded-md bg-sunk p-1 shadow-sunk', less ? 'max-h-[max(9rem,min(18rem,calc(100vh-39rem)))]' : 'max-h-[max(9rem,min(18rem,calc(100vh-36rem)))]')}>
    {children}
  </div>
)
