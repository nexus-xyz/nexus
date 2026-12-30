import { useState } from 'react'
import { Button } from '@/ui/Button'
import type { Output } from '../notebook'
import { Fallback } from '../output/Fallback'
import { Latex } from '../output/Latex'
import { NotebookImage } from '../output/NotebookImage'
import { notShown } from '../output/notShown'
import { Text } from '../output/Text'

interface OutputsProps {
  outputs: readonly Output[]
  /** Of the cell, from 1. */
  at: number
}

function Result({ output, at }: { output: Output; at: number }) {
  switch (output.kind) {
    case 'text':
      return <Text text={output.text} muted={output.from === 'stderr'} />
    case 'error':
      return <Text text={output.trace || [output.name, output.message].filter(Boolean).join(': ') || 'Error'} errorName={output.name} />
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
          {output.scripts && <p className="text-sm text-faint">Interactive content isn't shown.</p>}
        </>
      )
    case 'unsupported': {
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
  if (!outputs.length) return null
  return (
    <div className="flow-root min-w-0 space-y-2">
      {outputs.slice(0, count).map((output, n) => <Result key={n} output={output} at={at} />)}
      {outputs.length > count && <Button size="sm" variant="ghost" onClick={() => setCount(count + BATCH)}>Show more outputs</Button>}
    </div>
  )
}
