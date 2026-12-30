import { useContext, useState } from 'react'
import { Button } from '@/ui/Button'
import type { Output } from '../notebook'
import { Fallback } from '../output/Fallback'
import { Latex } from '../output/Latex'
import { NotebookImage } from '../output/NotebookImage'
import { Excerpt } from './Excerpt'
import { Current } from './FindBar'
import { terminal } from '../output/ansi'
import { Text, preview } from '../output/Text'
import { notShown } from '../output/notShown'

interface OutputsProps {
  outputs: readonly Output[]
  /** Of the cell, from 1. */
  at: number
}

const interactive = <p className="text-sm text-faint">Interactive content isn't shown.</p>

function Result({ output, at }: { output: Output; at: number }) {
  switch (output.kind) {
    case 'text':
      return <Text text={output.text} muted={output.from === 'stderr'} />
    case 'error':
      return <Text text={output.trace || [output.name, output.message].filter(Boolean).join(': ') || 'Error'} errorName={output.name} errorMessage={output.message} />
    case 'picture':
      return <NotebookImage picture={output.picture} alt={output.plain || 'Image in cell ' + at} plain={output.plain} />
    case 'latex':
      return <Latex tex={output.tex} plain={output.plain} />
    case 'markdown':
      return <Text text={output.text} markdown />
    case 'html':
      return (
        <>
          <Fallback html={output.html} plain={output.plain} scripts={output.scripts} />
          {output.scripts && interactive}
        </>
      )
    case 'unsupported': {
      if (output.type === 'application/javascript') {
        return (
          <>
            {output.plain && <Text text={output.plain} />}
            {interactive}
          </>
        )
      }
      if (output.plain) return <Text text={output.plain} />
      const kind = output.type.split('/', 1)[0]
      return <p className="text-sm text-muted-foreground">{notShown(kind === 'image' || kind === 'video' || kind === 'audio' ? kind : 'output')}</p>
    }
  }
}

// One cell can contain thousands of separate results, even when only that cell is on screen.
const BATCH = 50

export function Outputs({ outputs, at }: OutputsProps) {
  const [count, setCount] = useState(BATCH)
  const hit = useContext(Current)
  const target = hit?.cell === at - 1 ? hit.output : -1
  function render(output: Output, n: number) {
    let hidden = n === target && (output.kind === 'picture' || output.kind === 'latex')
    // Text that is drawn from its start or its end, so a match outside that cut is not on screen.
    const text = output.kind === 'text' ? output.text : output.kind === 'error' ? output.trace
      : output.kind === 'html' || output.kind === 'unsupported' ? output.plain?.trim() ? output.plain : undefined : undefined
    if (hit && n === target && text !== undefined) {
      const tail = output.kind === 'error'
      const { shown, more } = preview(text, 0, tail)
      if (more) {
        const length = terminal(shown).reduce((sum, run) => sum + run.text.length, 0)
        const offset = tail ? hit.length - length : 0
        hidden = hit.start < offset || hit.end > offset + length
      }
    }
    return (
      <div key={n} data-output={n} data-tail={output.kind === 'error' || undefined} data-prose={output.kind === 'markdown' || undefined}>
        <Result output={output} at={at} />
        {hidden ? <pre data-excerpt className="selectable whitespace-pre-wrap break-words font-mono text-sm">{hit?.excerpt}</pre> : <Excerpt cell={at - 1} output={n} />}
      </div>
    )
  }
  if (!outputs.length) return null
  return (
    <div className="flow-root min-w-0 space-y-2">
      {outputs.slice(0, count).map(render)}
      {outputs.length > count && <Button size="sm" variant="ghost" onClick={() => setCount(count + BATCH)}>Show more outputs</Button>}
      {/* Reveal just the selected output beyond the batch. A cell can have thousands. */}
      {target >= count && outputs[target] && render(outputs[target], target)}
    </div>
  )
}
