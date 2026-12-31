import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { findFile, isPdfPath, useFile, VIDEO } from '@/models/workbench/files'
import { isPhone } from '@/models/settings'
import { sayError } from '@/models/workbench/server'
import { CodeLines } from '@/ui/CodeBlock'
import { peekLines } from '../peekLines'
import { imageType } from './Previews'

// What a file name of an answer shows while the pointer rests on it: the lines it names, the picture, or why there is
// nothing to see. Videos and PDFs are not read for it: they are big. It shows once it has its size, and not before: a
// card that says "Loading…" picks a side for that, and then the picture has no room there (`data-coming`: ui/Comes.tsx).

const LINE = 18
const COMING = <i data-coming hidden />

/** `path` as the answer has it: often only the end of the real one. */
export function Peek({ session, path, line }: { session: string; path: string; line?: number }) {
  const found = useQuery({ queryKey: ['workbench', session, 'peek', path], queryFn: () => findFile(session, path), staleTime: 2_000, gcTime: 60_000 }).data
  if (!found) return COMING
  if (VIDEO.test(found) || isPdfPath(found)) return <Card path={found} words={`${isPhone() ? 'Tap' : 'Click'} to open this ${isPdfPath(found) ? 'PDF' : 'video'}.`} />
  return <Read session={session} path={found} line={line} />
}

function Read({ session, path, line }: { session: string; path: string; line?: number }) {
  const { data, error } = useFile(session, path)
  if (error) return <Card path={path} words={sayError(error)} />
  if (!data) return COMING
  if (imageType(path)) return data.cut ? <Card path={path} words={`This picture is too big to show here. ${isPhone() ? 'Tap' : 'Click'} to open it.`} /> : <Picture path={path} bytes={data.bytes} />
  if (data.text === undefined) return <Card path={path} words={`Nothing to show here for this kind of file. ${isPhone() ? 'Tap' : 'Click'} to open it.`} />
  if (!data.text.trim()) return <Card path={path} words="This file is empty." />
  return <Text path={path} text={data.text} line={line} />
}

const Head = ({ path }: { path: string }) => <p className="shrink-0 truncate border-b border-border px-3 py-1.5 font-mono text-xs text-muted-foreground">{path}</p>

const Card = ({ path, words }: { path: string; words: string }) => (
  <>
    <Head path={path} />
    <p className="px-3 py-2.5 text-sm text-muted-foreground">{words}</p>
  </>
)

function Picture({ path, bytes }: { path: string; bytes: Uint8Array }) {
  const [broken, setBroken] = useState(false)
  const [sized, setSized] = useState(false)
  const url = useMemo(() => URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: imageType(path) })), [path, bytes])
  useEffect(() => () => URL.revokeObjectURL(url), [url])
  if (broken) return <Card path={path} words="Couldn't show this picture." />
  return (
    <>
      {!sized && COMING}
      <Head path={path} />
      <div className="flex justify-center p-3">
        <img src={url} alt={path} onLoad={() => setSized(true)} onError={() => setBroken(true)} className="max-h-50 max-w-full object-contain" />
      </div>
    </>
  )
}

function Text({ path, text, line }: { path: string; text: string; line?: number }) {
  const shown = useMemo(() => peekLines(text, line), [text, line])
  const box = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => void (box.current!.scrollTop = (shown.top - shown.first) * LINE), [shown])
  const count = shown.text.split('\n').length
  return (
    <>
      <Head path={path} />
      <div ref={box} className="scroll-y max-h-56 min-h-0 overflow-auto py-1.5 font-mono text-xs" style={{ lineHeight: `${LINE}px` }}>
        <div className="relative flex w-max min-w-full">
          {shown.line && <span aria-hidden className="absolute inset-x-0 bg-selected" style={{ top: (shown.line - shown.first) * LINE, height: LINE }} />}
          <pre aria-hidden className="relative shrink-0 pr-3 pl-3 text-right text-faint select-none">{Array.from({ length: count }, (_, at) => shown.first + at).join('\n')}</pre>
          <pre className="selectable relative pr-3">
            <CodeLines text={shown.text} language={path.slice(path.lastIndexOf('.') + 1).toLowerCase()} />
          </pre>
        </div>
      </div>
    </>
  )
}
