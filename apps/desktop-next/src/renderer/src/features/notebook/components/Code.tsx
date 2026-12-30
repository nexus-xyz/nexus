import { type CSSProperties, type ReactNode, memo, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { HighlightResult } from 'streamdown/core'
import { Button } from '@/ui/Button'
import { coloured, highlighter } from '@/ui/highlighter'
import { preview } from '../output/Text'
import { Current } from './FindBar'
import '../code.css'

export function indent(line: string) {
  let n = 0
  for (const c of line) {
    if (c === ' ') n++
    else if (c === '\t') n += 4 - n % 4
    else break
  }
  return n
}

// A wbr gives the browser a choice without changing selection or search offsets.
function breaks(text: string, budget: { left: number }) {
  if (!budget.left) return text
  const parts: ReactNode[] = []
  let start = 0
  // Break after a run of operators, never inside `==` or `=>`.
  for (const match of text.matchAll(/[(,./]|=(?![=>~])/g)) {
    const end = match.index + 1
    parts.push(text.slice(start, end), <wbr key={end} />)
    start = end
    if (!--budget.left) break
  }
  if (!start) return text
  parts.push(text.slice(start))
  return parts
}

export function codeLines(text: string, tokens?: HighlightResult['tokens']) {
  const lines = text.split('\n', 4097)
  if (lines.length > 4096) return text
  const budget = { left: 2048 }
  return <code className="code-lines">{lines.map((line, i) => {
    const leading = line.match(/^[ \t]*/)![0]
    let skip = leading.length
    const runs = tokens?.[i]
    return (
      <span key={i} className="block" style={{ '--leading-space': indent(leading) + 'ch' } as CSSProperties}>
        {leading && <span className="whitespace-pre">{leading}</span>}
        {!line ? '\n' : !runs ? breaks(line.slice(skip), budget) : runs.map(({ content, color, htmlStyle }, n) => {
          const body = content.slice(skip)
          skip = Math.max(0, skip - content.length)
          if (!body) return null
          const { color: light = color, ...rest } = htmlStyle ?? {}
          return <span key={n} style={{ '--sdm-c': light, ...rest } as CSSProperties}>{breaks(body, budget)}</span>
        })}
      </span>
    )
  })}</code>
}

const Lines = memo(function Lines({ text, language }: { text: string; language: string }) {
  const [result, setResult] = useState(() => text.length <= 64 * 1024 ? coloured(text, language) : undefined)
  useEffect(() => {
    if (result || text.length > 64 * 1024) return
    let active = true
    const take = (answer: HighlightResult) => { if (active) setResult(answer) }
    const now = highlighter.highlight({ code: text, language: language as never, isIncomplete: false, themes: ['github-light', 'github-dark'] }, take)
    if (now) take(now)
    return () => { active = false }
  }, [text, language, result])
  return <pre className="selectable whitespace-pre-wrap wrap-anywhere">{codeLines(text, result?.tokens)}</pre>
})

// A single unbroken token can fill hundreds of rows before it reaches the character limit.
export function codePreview(source: string, steps: number, columns: number) {
  const part = preview(source, steps)
  if (steps) return part
  const limit = 24 * Math.max(1, columns - 2)
  if (part.shown.length <= limit) return part
  let start = 0
  for (const line of part.shown.split('\n')) {
    if (line.length > limit) return { shown: source.slice(0, start + limit), more: part.more ?? 'Show all' }
    start += line.length + 1
  }
  return part
}

export function Code({ source, language, at }: { source: string; language: string; at?: number }) {
  const [steps, expand] = useState(0)
  const gauge = useRef<HTMLSpanElement>(null)
  const [columns, resize] = useState(80)
  useLayoutEffect(() => {
    if (source.length < 256) return
    const unit = gauge.current!
    const parent = unit.parentElement!
    const measure = () => {
      const width = unit.getBoundingClientRect().width
      if (width && parent.clientWidth) resize(Math.floor(parent.clientWidth / width))
    }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(parent)
    return () => observer.disconnect()
  }, [source])
  const { shown, more } = codePreview(source, steps, columns)
  const hit = useContext(Current)
  const hidden = at != null && hit?.cell === at - 1 && hit.output === -1 && hit.end > shown.length
  return (
    <div data-source={at != null || undefined} data-whole-code>
      <span ref={gauge} className="absolute invisible w-[1ch]" aria-hidden />
      <Lines key={language + ':' + shown} text={shown} language={language} />
      {more && <Button size="sm" variant="ghost" onClick={() => expand(steps + 1)}>{more}</Button>}
      {steps > 0 && <Button size="sm" variant="ghost" onClick={() => expand(0)}>Show less</Button>}
      {hidden && <pre data-excerpt className="selectable whitespace-pre-wrap wrap-anywhere">{source.slice(Math.max(0, hit.start - 100), Math.min(hit.end + 100, hit.start + 2048))}</pre>}
    </div>
  )
}
