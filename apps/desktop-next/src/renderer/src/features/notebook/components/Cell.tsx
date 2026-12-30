import { memo, useEffect, useMemo, useState } from 'react'
import { useFile } from '@/models/workbench/files'
import { Markdown } from '@/ui/Markdown'
import type { Cell as Entry } from '../notebook'
import { splitProse, type Part } from '../prose'
import { wideFormulas } from '../wideFormulas'
import { notShown } from '../output/notShown'
import { Fallback } from '../output/Fallback'
import { heldHeight, mark, PICTURES, useHeldHeight } from '../output/held'
import { put } from '../layout'
import { Code } from './Code'
import { Excerpt } from './Excerpt'
import { Fence, Inner } from './Fence'
import { Outputs } from './Outputs'

interface Props {
  cell: Entry
  session: string
  language: string
  image(href: string): { path: string; type: string } | undefined
}

function MissingImage({ path }: { path?: string }) {
  return <p data-notice className="text-sm break-words text-muted-foreground">{notShown('image', path)}</p>
}

// Local files that could not be shown. Asking for one again takes a moment, in which its row would have no notice.
const missing = new Map<string, true>()

function Picture({ src, alt, path, name = mark(src) }: { src: string; alt: string; path?: string; name?: string }) {
  const [failed, setFailed] = useState<string>()
  const held = useHeldHeight(name)
  if (failed === src) return <MissingImage path={path} />
  return <img {...held} className="max-h-[70vh] max-w-full bg-paper object-contain" alt={alt} src={src} onError={() => setFailed(src)} />
}

function LocalImage({ session, path, type, alt }: { session: string; path: string; type: string; alt: string }) {
  const { data, isPending } = useFile(session, path)
  const src = useMemo(() => data && !data.cut ? URL.createObjectURL(new Blob([data.bytes as BlobPart], { type })) : undefined, [data, type])
  useEffect(() => () => { if (src) URL.revokeObjectURL(src) }, [src])
  const name = session + '\0' + path
  useEffect(() => {
    if (src) missing.delete(name)
    else if (!isPending) put(missing, name, true, PICTURES)
  }, [src, isPending, name])
  if (isPending) return missing.has(name) ? <MissingImage path={path} /> : <div style={{ height: heldHeight(name) }} />
  return src ? <Picture src={src} alt={alt} path={path} name={name} /> : <MissingImage path={path} />
}

const plain = 'selectable overflow-x-auto font-mono text-sm whitespace-pre-wrap break-words'

export const Cell = memo(function Cell({ cell, session, language, image }: Props) {
  if (cell.kind === 'broken') return <p className="text-sm text-muted-foreground">Couldn&apos;t read cell {cell.at}.</p>
  if (cell.kind === 'raw') return <pre data-source className={plain}>{cell.source}</pre>
  if (cell.kind === 'markdown') {
    const draw = (part?: Part, key?: number) => {
      if (!part) return null
      if (part.kind === 'markdown') {
        if (part.plain) return <pre key={key} className={plain}>{part.text}</pre>
        return <Inner key={key} value={index => draw(part.inner?.[index])}><Markdown text={part.text} code={Fence} whole /></Inner>
      }
      if (part.kind === 'html') return <Fallback key={key} html={part.html} scripts={false} prose />
      if (part.kind === 'missing') return <MissingImage key={key} path={part.name} />
      if ('src' in part) return <Picture key={key} src={part.src} alt={part.alt} path={part.name} />
      const file = image(part.path)
      return file ? <LocalImage key={key} session={session} {...file} alt={part.alt} /> : <MissingImage key={key} path={part.path} />
    }
    return (
      <div ref={wideFormulas} data-source data-prose className="space-y-3 [&_.prose>*>:is(p,ul,ol,blockquote,h1,h2,h3,h4,h5,h6)]:max-w-2xl">
        {splitProse(cell.source, cell.attachments).map(draw)}
        <Excerpt cell={cell.at - 1} output={-1} />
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
        <Code source={cell.source} language={language} at={cell.at} />
      </div>
      {cell.outputs.length > 0 && (
        <div className="ml-px pl-3">
          <Outputs outputs={cell.outputs} at={cell.at} />
        </div>
      )}
    </div>
  )
})
