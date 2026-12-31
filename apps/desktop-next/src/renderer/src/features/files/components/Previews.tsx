import { useCallback, useEffect, useMemo, useState } from 'react'
import { Button, EmptyState } from '@/ui'
import type { FileLink } from '@/lib/fileLinks'
import { FileOpener, Markdown } from '@/ui/Markdown'

const TYPES: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', avif: 'image/avif', bmp: 'image/bmp', ico: 'image/x-icon', svg: 'image/svg+xml' }
export const imageType = (path: string) => TYPES[path.slice(path.lastIndexOf('.') + 1).toLowerCase()]

/** A picture, fit to the pane or at its own size. A picture in an <img> runs no script, an SVG too. */
export function ImagePreview({ path, bytes }: { path: string; bytes: Uint8Array }) {
  const [actual, setActual] = useState(false)
  const [broken, setBroken] = useState(false)
  const url = useMemo(() => URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: imageType(path) })), [path, bytes])
  useEffect(() => () => URL.revokeObjectURL(url), [url])
  if (broken) return <EmptyState className="h-full" title="Couldn't show this image" description="Open the file on the computer that has it." />
  return (
    <div className="flex h-full min-h-0 flex-col">
      {/* `m-auto` in a flex box centers it both ways; at its own size it scrolls from its top left corner, where centering
          by alignment would cut that corner off. */}
      <div className="flex min-h-0 flex-1 overflow-auto p-4">
        <img src={url} alt={path} draggable={false} onError={() => setBroken(true)} className={actual ? 'm-auto max-w-none shrink-0' : 'm-auto max-h-full min-h-0 max-w-full min-w-0 object-contain'} />
      </div>
      <div className="flex shrink-0 justify-center border-t border-border p-1">
        <Button size="sm" onClick={() => setActual(!actual)}>
          {actual ? 'Fit image' : 'Actual size'}
        </Button>
      </div>
    </div>
  )
}

/** Where a link of a Markdown file points inside the folder, or undefined for a web address. */
export function linked(from: string, href: string): string | undefined {
  if (/^[a-z][a-z0-9+.-]*:|^\/\/|^#/i.test(href)) return undefined
  const parts = href.startsWith('/') ? [] : from.split('/').slice(0, -1)
  // Decoded already (lib/fileLinks): a name may hold a % of its own.
  for (const part of href.split('/')) {
    if (part === '..') parts.pop()
    else if (part && part !== '.') parts.push(part)
  }
  return parts.join('/')
}

export function MarkdownPreview({ path, text, onOpen }: { path: string; text: string; onOpen(path: string): void }) {
  // Links of the file point from its folder.
  const open = useCallback(
    (file: FileLink) => {
      const to = linked(path, file.path)
      if (to) onOpen(to)
    },
    [path, onOpen],
  )
  return (
    <div tabIndex={-1} className="scroll-y h-full overflow-y-auto px-5 py-4">
      <FileOpener value={open}>
        <Markdown text={text} />
      </FileOpener>
    </div>
  )
}

// The file's page in a frame with nothing allowed: no script, no request, no form. Its own styles and data: pictures
// show.
const POLICY = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:">`

export function HtmlPreview({ path, text }: { path: string; text: string }) {
  return (
    <div className="flex h-full min-h-0 flex-col">
      <p className="shrink-0 border-b border-border px-3 py-1 text-xs text-muted-foreground">Read-only preview · linked files aren&apos;t loaded</p>
      <iframe title={path} sandbox="" srcDoc={POLICY + text} className="min-h-0 flex-1 bg-paper" />
    </div>
  )
}

const VIDEO_TYPES: Record<string, string> = { mp4: 'video/mp4', webm: 'video/webm', mov: 'video/quicktime' }

export function VideoPreview({ path, bytes }: { path: string; bytes: Uint8Array }) {
  const url = useMemo(() => URL.createObjectURL(new Blob([bytes as BlobPart], { type: VIDEO_TYPES[path.slice(path.lastIndexOf('.') + 1).toLowerCase()] })), [path, bytes])
  useEffect(() => () => URL.revokeObjectURL(url), [url])
  const [state, setState] = useState<{ url: string; broken: boolean }>()
  if (state?.url === url && state.broken) return <p className="p-4 text-center text-sm text-muted-foreground">Couldn&apos;t load the video.</p>
  return (
    <div className="flex h-full min-h-0 flex-col items-center justify-center gap-2 p-3">
      {state?.url !== url && <p className="text-xs text-muted-foreground">Loading video…</p>}
      <video aria-label={path} controls src={url} onLoadedData={() => setState({ url, broken: false })} onError={() => setState({ url, broken: true })} className="max-h-full min-h-0 max-w-full" />
    </div>
  )
}
