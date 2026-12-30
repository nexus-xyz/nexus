import { memo, useEffect, useMemo, useState } from 'react'
import { useFile } from '@/models/workbench/files'
import { Markdown } from '@/ui/Markdown'
import type { Cell as Entry } from '../notebook'
import { splitProse } from '../prose'
import { Fallback } from '../output/Fallback'
import { Code } from './Code'
import { Fence } from './Fence'
import { Outputs } from './Outputs'

interface Props {
  cell: Entry
  session: string
  language: string
  image(href: string): { path: string; type: string } | undefined
}

function Picture({ src, alt }: { src: string; alt: string }) {
  const [failed, setFailed] = useState<string>()
  if (failed === src) return <p className="text-sm text-muted-foreground">{alt || "Couldn't show this image."}</p>
  return <img className="max-h-[70vh] max-w-full bg-paper object-contain" alt={alt} src={src} onError={() => setFailed(src)} />
}

function LocalImage({ session, path, type, alt }: { session: string; path: string; type: string; alt: string }) {
  const { data, isPending } = useFile(session, path)
  const src = useMemo(() => data && !data.cut ? URL.createObjectURL(new Blob([data.bytes as BlobPart], { type })) : undefined, [data, type])
  useEffect(() => () => { if (src) URL.revokeObjectURL(src) }, [src])
  if (isPending) return null
  return src ? <Picture src={src} alt={alt} /> : <p className="text-sm text-muted-foreground">{alt || path}</p>
}

const plain = 'selectable overflow-x-auto font-mono text-sm whitespace-pre-wrap break-words'

export const Cell = memo(function Cell({ cell, session, language, image }: Props) {
  if (cell.kind === 'broken') return <p className="text-sm text-muted-foreground">Couldn&apos;t read cell {cell.at}.</p>
  if (cell.kind === 'raw') return <pre className={plain}>{cell.source}</pre>
  if (cell.kind === 'markdown') {
    return (
      <div data-prose className="space-y-3 [&_.prose>*>:is(p,ul,ol,blockquote,h1,h2,h3,h4,h5,h6)]:max-w-2xl">
        {splitProse(cell.source, cell.attachments).map((part, i) => {
          if (part.kind === 'markdown') return part.plain ? <pre key={i} className={plain}>{part.text}</pre> : <Markdown key={i} text={part.text} code={Fence} />
          if (part.kind === 'html') return <Fallback key={i} html={part.html} scripts={false} />
          if ('src' in part) return <Picture key={i} src={part.src} alt={part.alt} />
          const file = image(part.path)
          return file ? <LocalImage key={i} session={session} {...file} alt={part.alt} /> : <span key={i}>{part.alt}</span>
        })}
      </div>
    )
  }
  return (
    <div className="space-y-1">
      <div className="relative rounded-control border border-border bg-well px-3 py-2.5 font-mono text-sm leading-5">
        {cell.count != null && (
          <span className="absolute right-full mr-2 text-right text-xs leading-5 text-faint select-none">
            {cell.count >= 1000 ? cell.count : '[' + cell.count + ']'}
          </span>
        )}
        <Code source={cell.source} language={language} />
      </div>
      {cell.outputs.length > 0 && (
        <div className="ml-px pl-3">
          <Outputs outputs={cell.outputs} at={cell.at} />
        </div>
      )}
    </div>
  )
})
