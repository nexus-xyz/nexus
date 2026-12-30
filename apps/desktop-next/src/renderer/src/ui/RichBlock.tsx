import { useEffect, useId, useState } from 'react'
import { Check, Code, Copy, Expand, Eye } from 'lucide-react'
import type { CustomRendererProps } from 'streamdown/core'
import { useDark } from '@/lib/useDark'
import { Button, IconButton } from './Button'
import { Modal } from './Dialog'

// A diagram or a formula in an answer: drawn once its fence is whole, with its source a press away. Each library loads
// with the first block that needs it.

// A diagram can name pictures and styles of the web, and would ask for them by itself. Such a one shows as its source.
const LOADS = /\bimg\s*:|\bimage\s*:|url\s*\(|@import|<\s*\/?\s*(img|image|link|style|iframe|script|video|audio|source|use)\b|\\[0-9a-f]{2,6}/i
export const loadsFromWeb = (code: string) => LOADS.test(code)

async function draw(kind: 'diagram' | 'math', code: string, dark: boolean, id: string): Promise<string> {
  if (kind === 'math') {
    const [katex] = await Promise.all([import('katex'), import('katex/dist/katex.min.css')])
    return katex.default.renderToString(code, { displayMode: true, output: 'htmlAndMathml' })
  }
  if (loadsFromWeb(code)) throw new Error('It loads content from the web.')
  const { mermaid } = await import('@streamdown/mermaid')
  // Mermaid's default flowchart shadows turn into a glow on dark backgrounds.
  const config = { look: 'classic', theme: dark ? 'dark' : 'neutral', securityLevel: 'strict', suppressErrorRendering: true } as const
  return (await mermaid.getMermaid(config).render(id, code)).svg
}

function Block({ kind, code, language, isIncomplete }: CustomRendererProps & { kind: 'diagram' | 'math' }) {
  const id = `rich${useId().replace(/\W/g, '')}`
  const dark = useDark()
  const [drawn, setDrawn] = useState<{ html?: string; failed?: boolean }>({})
  const [source, setSource] = useState(false)
  const [attempt, setAttempt] = useState(0)
  const [copied, setCopied] = useState(false)
  const [full, setFull] = useState(false)
  useEffect(() => {
    if (isIncomplete) return
    let gone = false
    draw(kind, code, dark, `${id}-${attempt}-${dark ? 'd' : 'l'}`).then(
      (html) => !gone && setDrawn({ html }),
      () => !gone && setDrawn({ failed: true }),
    )
    return () => void (gone = true)
  }, [kind, code, dark, id, attempt, isIncomplete])
  if (isIncomplete)
    return <p className="rounded-md bg-well px-3 py-4 text-sm text-faint">{kind === 'diagram' ? 'Loading the diagram…' : 'Loading the math…'}</p>
  const label = kind === 'diagram' ? 'Mermaid diagram' : 'Mathematical text'
  const toggle = source ? (kind === 'diagram' ? 'Show diagram' : 'Show math') : kind === 'diagram' ? 'Show code' : 'Show LaTeX'
  const picture = <div role="img" aria-label={label} className="flex justify-center overflow-x-auto px-3 py-3 [&_svg]:h-auto [&_svg]:max-w-full" dangerouslySetInnerHTML={{ __html: drawn.html ?? '' }} />
  return (
    <div className="group/rich relative rounded-md ring-1 ring-ring-panel">
      <div className="transition-state absolute top-1 right-1 flex items-center gap-0.5 rounded-sm bg-card pl-2 opacity-0 group-focus-within/rich:opacity-100 group-hover/rich:opacity-100 [@media(hover:none)]:static [@media(hover:none)]:justify-end [@media(hover:none)]:opacity-100">
        <span className="text-xs text-faint">{language === 'formula' ? 'latex' : 'mermaid'}</span>
        <IconButton icon={source ? Eye : Code} label={toggle} size="sm" onClick={() => setSource(!source)} />
        {kind === 'diagram' && drawn.html && !source && <IconButton icon={Expand} label="Show full size" size="sm" onClick={() => setFull(true)} />}
        <IconButton
          icon={copied ? Check : Copy}
          label={copied ? 'Copied' : 'Copy'}
          size="sm"
          onClick={() => void navigator.clipboard.writeText(code).then(() => (setCopied(true), setTimeout(() => setCopied(false), 1400)))}
        />
      </div>
      {drawn.failed && !source && (
        <div role="alert" className="flex items-center gap-2 px-3 py-3 text-sm text-muted-foreground">
          {kind === 'diagram' ? (loadsFromWeb(code) ? "This diagram isn't shown because it loads content from the web." : "Couldn't show the diagram.") : "Couldn't show the math."}
          <Button size="sm" onClick={() => (setDrawn({}), setAttempt(attempt + 1))}>
            Retry
          </Button>
        </div>
      )}
      {source || drawn.failed ? (
        <pre className="selectable overflow-x-auto px-3 py-3 font-mono text-xs text-foreground">{code}</pre>
      ) : drawn.html ? (
        picture
      ) : (
        <p aria-busy className="px-3 py-4 text-sm text-faint">
          {kind === 'diagram' ? 'Loading the diagram…' : 'Loading the math…'}
        </p>
      )}
      {full && (
        <Modal title={label} onClose={() => setFull(false)} className="top-8 max-h-[calc(100vh-64px)] w-[calc(100vw-48px)] overflow-auto">
          {picture}
        </Modal>
      )}
    </div>
  )
}

export const Diagram = (props: CustomRendererProps) => <Block {...props} kind="diagram" />
export const Formula = (props: CustomRendererProps) => <Block {...props} kind="math" />
