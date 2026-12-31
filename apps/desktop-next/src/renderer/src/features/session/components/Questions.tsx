import { type KeyboardEvent, useContext, useEffect, useRef, useState } from 'react'
import { showHidden } from '@shared/links'
import { agentName } from '@/lib/format'
import { cn } from '@/lib/cn'
import { Button, Input } from '@/ui'
import { useAim } from '@/ui/aim'
import { nextStep, type Question, questionsOf, receipt } from '../questions'
import { Card, type CardProps, OnPage, useAnswer, useArrive } from './Card'

/** What the agent asks. On a page with cards of many sessions one question with choices takes one press. */
export function Questions(props: CardProps) {
  const page = useContext(OnPage)
  const [one, ...more] = questionsOf(props.prompt)
  return page && one && more.length === 0 && one.options.length > 0 && !one.many && !one.secret ? <OnePress {...props} one={one} /> : <Whole {...props} />
}

/** A choice that fits on a button. */
const SHORT = 28

/** The question is the title, and each choice is its answer: a press sends it. */
function OnePress({ session, prompt, more, agent, one }: CardProps & { one: Question }) {
  const { sent, error, answer, sending } = useAnswer(session, prompt.requestId)
  const [own, setOwn] = useState<string>()
  const aim = useAim(prompt.requestId)
  const send = (words: string) => {
    const answers = { [one.id]: [words] }
    void answer('allow', { answers, message: receipt([one], answers) })
  }
  const buttons = one.options.length <= 4 && one.options.every(({ label, description }) => !description && label.length <= SHORT)
  const field = useRef<HTMLInputElement>(null)
  const reply = useRef<HTMLButtonElement>(null)
  const cancel = () => {
    setOwn(undefined)
    requestAnimationFrame(() => reply.current?.focus())
  }
  return (
    <Card
      agent={agent}
      title={showHidden(one.question)}
      error={error}
      more={more}
      note={sent ? sending : undefined}
      footer={
        own === undefined && (
          <>
            <Button size="sm" variant="ghost" disabled={sent} onClick={() => void answer('deny', { message: 'The person skipped the question.' })}>
              Skip
            </Button>
            <Button ref={reply} size="sm" variant="ghost" disabled={sent} onClick={() => (setOwn(''), requestAnimationFrame(() => field.current?.focus()))}>
              Reply
            </Button>
            {buttons && (
              <span className="flex flex-row-reverse flex-wrap-reverse justify-end gap-2">
                {one.options.toReversed().map(({ label }) => (
                  <Button key={label} size="sm" disabled={sent} {...aim(() => send(label))}>
                    {showHidden(label)}
                  </Button>
                ))}
              </span>
            )}
          </>
        )
      }
    >
      {own === undefined && !buttons && (
        <div className="scroll-y -m-1 flex min-h-0 flex-col gap-1.5 p-1">
          {one.options.map(({ label, description }) => (
            <button key={label} type="button" disabled={sent} {...aim(() => send(label))} className="transition-state press flex min-h-9 shrink-0 flex-col justify-center rounded-control bg-control px-3 py-1.5 text-left text-sm text-foreground shadow-raised hover:bg-control-hover disabled:opacity-50">
              {showHidden(label)}
              {description && <span className="text-xs text-muted-foreground">{showHidden(description)}</span>}
            </button>
          ))}
        </div>
      )}
      {own !== undefined && (
        <form
          className="flex flex-wrap gap-2"
          onSubmit={(event) => {
            event.preventDefault()
            if (own.trim() && !sent) send(own.trim())
          }}
        >
          <Input
            ref={field}
            aria-label={`Your own answer to: ${one.question}`}
            placeholder="Write your answer…"
            value={own}
            disabled={sent}
            onChange={(event) => setOwn(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || own || event.nativeEvent.isComposing) return
              event.preventDefault()
              event.stopPropagation()
              cancel()
            }}
            className="w-full"
          />
          <Button type="button" size="sm" variant="ghost" disabled={sent} onClick={cancel}>
            Cancel
          </Button>
          <Button type="submit" size="sm" variant="primary" disabled={sent || !own.trim()}>
            Send
          </Button>
        </form>
      )}
    </Card>
  )
}

/** One question at a time. Several end with a review. */
function Whole({ session, prompt, more, agent }: CardProps) {
  const { sent, error, answer, sending } = useAnswer(session, prompt.requestId)
  // There the question itself is the title, as on the cards beside it.
  const page = useContext(OnPage) !== undefined
  const element = useRef<HTMLElement>(null)
  const questions = questionsOf(prompt)
  const [step, setStep] = useState(0)
  // Answers live here and nowhere else: a private one must not outlast the card.
  const [picked, setPicked] = useState<Record<string, string[]>>({})
  const [own, setOwn] = useState<Record<string, string>>({})
  const valuesOf = (picks: Record<string, string[]>): Record<string, string[]> =>
    Object.fromEntries(questions.map(({ id, many }) => [id, own[id]?.trim() ? [...(many ? (picks[id] ?? []) : []), own[id].trim()] : (picks[id] ?? [])]))
  const answers = valuesOf(picked)
  const done = questions.filter(({ id }) => answers[id]!.length > 0).length
  const several = questions.length > 1
  const review = several && step === questions.length
  const now = questions[step]

  useArrive(element, () => element.current?.querySelector<HTMLElement>('[data-first]'))

  const pick = (one: Question, label: string) => {
    const had = picked[one.id] ?? []
    const next = { ...picked, [one.id]: had.includes(label) ? had.filter((each) => each !== label) : one.many ? [...had, label] : [label] }
    setPicked(next)
    if (one.many) return
    setOwn({ ...own, [one.id]: '' })
    if (several && next[one.id]!.length > 0) go(nextStep(questions, { ...answers, [one.id]: [label] }, step))
  }
  const submit = () => {
    if (sent || done < questions.length || questions.length === 0) return
    void answer('allow', { answers, message: receipt(questions, answers), secret: questions.some(({ secret }) => secret) }).then(() => setOwn((was) => Object.fromEntries(Object.entries(was).filter(([id]) => !questions.some((one) => one.id === id && one.secret)))))
  }
  const forward = () => (several && !review ? go(nextStep(questions, answers, step)) : submit())
  const ready = review || !several ? done === questions.length && done > 0 : answers[now!.id]!.length > 0

  // The button that had the focus goes with its question. Without the next one taking it, the keys would do nothing more.
  const keys = useRef(false)
  useEffect(() => {
    if (!keys.current) return
    keys.current = false
    element.current?.querySelector('[role=tab][aria-selected=true]')?.scrollIntoView({ block: 'nearest' })
    ;(element.current?.querySelector<HTMLElement>('[data-first]') ?? element.current)?.focus({ preventScroll: true })
  }, [step])
  const go = (to: number) => {
    keys.current = !!element.current?.contains(document.activeElement)
    setStep(to)
  }

  const press = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.repeat || event.nativeEvent.isComposing || event.metaKey || event.ctrlKey || event.altKey) return
    const field = event.target instanceof HTMLInputElement
    // On the choice that is picked already, Enter goes on. A press on it would take the choice away.
    const chosen = event.target instanceof HTMLElement && event.target.getAttribute('role') === 'radio' && event.target.getAttribute('aria-checked') === 'true'
    if (event.key === 'Enter' && (field || event.target === element.current || review || chosen) && (chosen || !(event.target instanceof HTMLButtonElement))) {
      event.preventDefault()
      if (ready) forward()
    }
    if (field) return
    const at = Number(event.key) - 1
    if (now?.options[at]) {
      event.preventDefault()
      pick(now, now.options[at].label)
      element.current?.querySelectorAll<HTMLElement>('[role=radio], [role=checkbox]')[at]?.focus({ preventScroll: true })
    } else if (now && at === now.options.length) {
      event.preventDefault()
      element.current?.querySelector('input')?.focus()
    }
    if (several && event.key === 'ArrowRight') go(Math.min(step + 1, questions.length))
    if (several && event.key === 'ArrowLeft') go(Math.max(step - 1, 0))
  }

  const waits = prompt.ask?.input.isBlocking === false ? 'Work can continue while you answer.' : undefined
  return (
    <Card
      element={element}
      agent={agent}
      onKeyDown={press}
      title={page && now ? showHidden(now.question) : page && review ? 'Send these answers?' : several ? `${agentName(agent)} has ${questions.length} questions` : `${agentName(agent)} has a question`}
      note={sent ? sending : several ? `${done} of ${questions.length} answered` : waits}
      error={error}
      more={more}
      footer={
        <span className={page ? 'flex flex-row-reverse flex-wrap-reverse justify-end gap-2' : 'contents'}>
          <Button size={page ? 'sm' : undefined} variant={page ? 'ghost' : undefined} disabled={sent} onClick={() => void answer('deny', { message: 'The person skipped the question.' })}>
            Skip
          </Button>
          {questions.length > 0 && (
            <Button size={page ? 'sm' : undefined} variant="primary" disabled={sent || !ready} onClick={forward}>
              {several && !review ? 'Next' : 'Submit answer'}
            </Button>
          )}
        </span>
      }
    >
      {several && (
        <div role="tablist" aria-label="Questions" className="scroll-y -ml-1 flex max-h-24 shrink-0 flex-wrap gap-1">
          {[...questions.map(({ header }, at) => header ?? `Question ${at + 1}`), 'Review'].map((name, at) => (
            <button key={at} type="button" role="tab" aria-selected={at === step} onClick={() => setStep(at)} className={cn('touch transition-state min-h-7 max-w-full shrink-0 rounded-sm px-2.5 text-sm wrap-anywhere hover:bg-hover', at === step ? 'bg-selected text-foreground' : 'text-muted-foreground')}>
              {name}
            </button>
          ))}
        </div>
      )}
      <div className="scroll-y -mx-1 -mt-0.5 min-h-0 px-1 py-0.5">
        {questions.length === 0 && <p className="text-sm text-muted-foreground">Couldn&apos;t show this question. Skip it and the agent can ask again.</p>}
        {review &&
          questions.map((one, at) => (
            <button key={one.id} type="button" onClick={() => setStep(at)} className="transition-state flex w-full flex-col rounded-sm px-2 py-1.5 text-left text-sm hover:bg-hover">
              <span className="text-muted-foreground">{showHidden(one.question)}</span>
              <span className={answers[one.id]!.length ? 'break-words text-foreground' : 'text-faint'}>{answers[one.id]!.length === 0 ? 'No answer yet' : one.secret ? 'Private answer' : answers[one.id]!.join(', ')}</span>
            </button>
          ))}
        {now && !review && (
          <fieldset key={now.id} className="animate-fade flex flex-col gap-1.5">
            {!page && <legend className="selectable mb-2 text-foreground">{showHidden(now.question)}</legend>}
            {now.many && <p className="text-xs text-muted-foreground">Choose one or more.</p>}
            {now.options.map(({ label, description }, at) => {
              const on = picked[now.id]?.includes(label) ?? false
              return (
                <button
                  key={label}
                  type="button"
                  role={now.many ? 'checkbox' : 'radio'}
                  aria-checked={on}
                  data-first={at === 0 || undefined}
                  onClick={() => pick(now, label)}
                  className={cn('transition-state flex min-h-9 items-center gap-2.5 rounded-control px-2.5 py-1.5 text-left text-sm text-foreground', on ? 'bg-selected ring-1 ring-grip ring-inset' : 'bg-control shadow-raised hover:bg-control-hover active:brightness-95')}
                >
                  <span aria-hidden className={cn('transition-state flex size-5 shrink-0 items-center justify-center rounded-xs text-xs font-medium', on ? 'bg-primary text-primary-foreground' : 'bg-key shadow-key')}>{at + 1}</span>
                  <span className="flex min-w-0 flex-col">
                    {showHidden(label)}
                    {description && <span className="text-xs text-muted-foreground">{showHidden(description)}</span>}
                  </span>
                </button>
              )
            })}
            <Input
              type={now.secret ? 'password' : 'text'}
              autoComplete="off"
              spellCheck={!now.secret}
              data-first={now.options.length === 0 || undefined}
              aria-label={`Your own answer to: ${now.question}`}
              placeholder={now.secret ? 'Write your private answer…' : 'Write your answer…'}
              value={own[now.id] ?? ''}
              disabled={sent}
              onChange={(event) => {
                setOwn({ ...own, [now.id]: event.target.value })
                if (!now.many) setPicked({ ...picked, [now.id]: [] })
              }}
              className="text-sm"
            />
            {now.secret && <p className="text-xs text-muted-foreground">Only the agent sees this. It isn&apos;t shown in the conversation.</p>}
          </fieldset>
        )}
      </div>
    </Card>
  )
}
