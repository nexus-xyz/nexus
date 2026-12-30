import { useState } from 'react'
import { Button } from '@/ui/Button'
import { Markdown } from '@/ui/Markdown'
import { terminal } from './ansi'
import { traceback } from './traceback'

const LINES = 24
const LIMIT = 16_384
const STEP = 256 * 1024

// Bound the work before parsing colours or Markdown, including a file with one very long line.
function initial(text: string, tail: boolean) {
  if (tail) {
    const last = text.slice(-LIMIT)
    let start = last.endsWith('\n') ? last.length - 1 : last.length
    for (let i = 0; i < LINES; i++) {
      if (!start) return last
      start = last.lastIndexOf('\n', start - 1)
      if (start < 0) return last
    }
    return last.slice(start + 1)
  }
  const head = text.slice(0, LIMIT)
  let end = 0
  for (let i = 0; i < LINES; i++) {
    end = head.indexOf('\n', end) + 1
    if (!end) return head
  }
  return head.slice(0, end)
}

export function preview(text: string, steps: number, tail = false) {
  const length = initial(text, tail).length + steps * STEP
  const shown = tail ? text.slice(-length) : text.slice(0, length)
  const remaining = text.length - shown.length
  return { shown, more: remaining > STEP ? 'Show more' : remaining ? 'Show all' : undefined }
}

function lines(shown: string, muted?: boolean, errorName?: string, errorMessage?: string) {
  const { runs, message, after } = errorName === undefined ? { runs: terminal(shown), message: '', after: '' } : traceback(shown, errorName, errorMessage)
  // No line here is surely the message, or a long trace cut it off: say what the notebook itself recorded.
  const recorded = errorName === undefined || message ? '' : terminal([errorName, errorMessage].filter(Boolean).join(': ').slice(0, LIMIT)).map((run) => run.text).join('')
  return (
    <div className={'selectable font-mono text-sm leading-5 ' + (muted ? 'text-muted-foreground' : 'text-foreground')}>
      {recorded && <pre data-notice className="whitespace-pre-wrap wrap-anywhere"><span className="text-destructive font-bold">{recorded}</span></pre>}
      {runs.length > 0 && (
        <pre className="scroll-edges-x overflow-x-auto whitespace-pre">
          {runs.map(({ text, className }, i) => className ? <span key={i} className={className}>{text}</span> : text)}
        </pre>
      )}
      {message && <pre className="whitespace-pre-wrap wrap-anywhere"><span className="text-destructive font-bold">{message}</span></pre>}
      {after && <pre className="scroll-edges-x overflow-x-auto whitespace-pre text-muted-foreground">{after}</pre>}
    </div>
  )
}

export function Text({ text, errorName, errorMessage, muted, markdown }: { text: string; errorName?: string; errorMessage?: string; muted?: boolean; markdown?: boolean }) {
  const [expanded, setExpanded] = useState<{ text: string; steps: number }>()
  const steps = expanded?.text === text ? expanded.steps : 0
  const { shown, more } = preview(text, steps, errorName !== undefined)
  return (
    <>
      {markdown ? <Markdown text={shown} whole /> : lines(shown, muted, errorName, errorMessage)}
      {more && <Button size="sm" variant="ghost" onClick={() => setExpanded({ text, steps: steps + 1 })}>{more}</Button>}
      {steps > 0 && <Button size="sm" variant="ghost" onClick={() => setExpanded(undefined)}>Show less</Button>}
    </>
  )
}
