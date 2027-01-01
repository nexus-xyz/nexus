import { useCallback, useEffect, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { ChevronLeft, ChevronRight, Download, ImageOff, Maximize2, Paperclip, Play, X, ZoomIn, ZoomOut } from 'lucide-react'
import { lightsRoom } from '@shared/titleBar'
import { useSettings } from '@/models/settings'
import { call, platform } from '@/services/platform'
import { Button, Icon, IconButton, Modal, Spinner } from '@/ui'
import { download } from '../files'
import { fileSize, mediaType, previewBlob, type Attachment } from '../media'

// Only mounted for a visible thumbnail or an open viewer. They can share the same read.
// Keep bytes in memory for the view's lifetime. Neither path calls saveFile.
function Preview({ file, full = false, zoom = 1 }: { file: Attachment; full?: boolean; zoom?: number }) {
  const type = mediaType(file)!
  const { data, isError, refetch, isFetching } = useQuery({
    queryKey: ['board-media', file.id, type],
    queryFn: async () => previewBlob(type, await call('board.download', { id: file.id })),
    retry: false, staleTime: Infinity, gcTime: 0,
  })
  const [broken, setBroken] = useState(false)
  const source = useCallback((element: HTMLImageElement | HTMLVideoElement | null) => {
    if (!element || !data) return
    const url = URL.createObjectURL(data)
    element.src = url
    return () => {
      if (element instanceof HTMLVideoElement) {
        element.pause()
        element.removeAttribute('src')
        element.load()
      }
      URL.revokeObjectURL(url)
    }
  }, [data])
  if (isFetching || (!data && !isError)) return <Spinner size={18} />
  if (isError || broken)
    return (
      <span className="flex flex-col items-center gap-2 text-sm text-muted-foreground">
        <Icon icon={ImageOff} size={20} />
        Preview unavailable
        {full && isError && <Button size="sm" onClick={() => void refetch()}>Try again</Button>}
      </span>
    )
  if (type.startsWith('video/'))
    return <video aria-label={file.name} className="h-full w-full object-contain" ref={source} autoPlay controls playsInline onError={() => setBroken(true)} />
  if (!full) return <img ref={source} alt="" className="size-full object-contain" onError={() => setBroken(true)} />
  return (
    <div className="size-full overflow-auto" tabIndex={0} aria-label="Image">
      <img ref={source} alt={file.name} className="max-w-none object-contain" style={{ width: `${zoom * 100}%`, height: `${zoom * 100}%` }} onError={() => setBroken(true)} />
    </div>
  )
}

function Thumbnail({ file }: { file: Attachment }) {
  const part = useRef<HTMLSpanElement>(null)
  const [visible, setVisible] = useState(false)
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(!!entry?.isIntersecting), { rootMargin: '240px' })
    observer.observe(part.current!)
    return () => observer.disconnect()
  }, [])
  return <span ref={part} className="flex h-44 w-full items-center justify-center bg-hover">{visible && <Preview file={file} />}</span>
}

function Viewer({ files, index, select }: { files: Attachment[]; index: number; select(index?: number): void }) {
  const { has, os } = platform()
  const windowZoom = useSettings((s) => s.zoom)
  const lights = has.ownTitleBar && os === 'mac' ? lightsRoom(windowZoom) : 0
  const file = files[index]!
  const [zoom, setZoom] = useState(1)
  const image = mediaType(file)!.startsWith('image/')
  const move = (by: number) => {
    const next = index + by
    if (!files[next]) return
    setZoom(1)
    select(next)
  }
  return (
    <Modal title={file.name} onClose={() => select()} className="top-0 h-dvh w-dvw rounded-none bg-background">
      <div className="flex min-h-0 flex-1 flex-col" onKeyDown={(event) => {
        if (event.target instanceof HTMLVideoElement || zoom !== 1) return
        if (event.key === 'ArrowLeft') move(-1)
        else if (event.key === 'ArrowRight') move(1)
        else return
        event.preventDefault()
      }}>
        <div className="drag flex shrink-0 items-center gap-2 border-b border-border px-3 py-2">
          <span className="min-w-0 flex-1 truncate text-sm font-medium" style={{ marginLeft: lights }}>{file.name}</span>
          <span className="text-xs text-muted-foreground max-sm:hidden">{fileSize(file.size)}</span>
          <IconButton icon={Download} label="Download" onClick={() => void download(file.id, file.name)} />
          <IconButton icon={X} label="Close preview" data-autofocus onClick={() => select()} />
        </div>
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <Preview key={`${index}-${file.id}`} file={file} full zoom={zoom} />
        </div>
        {(image || files.length > 1) && (
          <div className="flex shrink-0 items-center justify-center gap-2 border-t border-border p-2">
            {files.length > 1 && <>
              <IconButton label="Previous attachment" icon={ChevronLeft} disabled={!index} onClick={() => move(-1)} />
              <span aria-live="polite" className="text-sm tabular-nums">{index + 1} / {files.length}</span>
              <IconButton label="Next attachment" icon={ChevronRight} disabled={index === files.length - 1} onClick={() => move(1)} />
            </>}
            {image && <>
              <IconButton label="Zoom out" icon={ZoomOut} disabled={zoom === 1} onClick={() => setZoom(zoom / 2)} />
              <Button variant="ghost" size="sm" aria-label="Fit image" onClick={() => setZoom(1)}>{zoom === 1 ? 'Fit' : `${zoom}×`}</Button>
              <IconButton label="Zoom in" icon={ZoomIn} disabled={zoom === 8} onClick={() => setZoom(zoom * 2)} />
            </>}
          </div>
        )}
      </div>
    </Modal>
  )
}

export function Attachments({ files }: { files: Attachment[] }) {
  const [open, setOpen] = useState<{ index: number; id: string }>()
  const items = files.map((file) => ({ file, type: mediaType(file) }))
  const previews = items.filter((item) => item.type)
  const media = previews.map((item) => item.file)
  const select = (index?: number) => setOpen(index === undefined ? undefined : { index, id: media[index]!.id })
  return (
    <div className="mt-1.5 flex flex-wrap items-start gap-2">
      {items.map((item, i) => {
        const { file, type } = item
        const save = () => void download(file.id, file.name)
        if (!type) return <Button key={`${i}-${file.id}`} size="sm" className="max-w-full" icon={Paperclip} onClick={save} aria-label={`Download ${file.name}`}><span className="truncate">{file.name}</span><Icon icon={Download} size={12} /></Button>
        const index = previews.indexOf(item)
        const video = type.startsWith('video/')
        return (
          <div key={`${i}-${file.id}`} className="w-full max-w-sm overflow-hidden rounded-lg border border-border">
            <button type="button" aria-label={`${video ? 'Play' : 'View'} ${file.name}`} onClick={() => select(index)} className="group/preview relative flex w-full items-center justify-center focus-visible:outline-offset-[-2px]">
              {video ? <span className="flex h-28 w-full items-center justify-center bg-hover"><span className="rounded-full bg-lid p-3 shadow-pop group-hover/preview:bg-control-hover"><Icon icon={Play} size={22} /></span></span> : <>
                <Thumbnail file={file} />
                <span className="absolute right-2 bottom-2 rounded-sm bg-lid p-1.5 opacity-0 shadow-pop finger:opacity-100 group-focus-visible/preview:opacity-100 group-hover/preview:opacity-100"><Icon icon={Maximize2} size={14} /></span>
              </>}
            </button>
            <div className="flex items-center gap-2 px-3 py-2">
              <span className="min-w-0 flex-1 truncate text-sm">{file.name}</span>
              <span className="shrink-0 text-xs text-faint">{fileSize(file.size)}</span>
              <IconButton size="sm" icon={Download} label={`Download ${file.name}`} onClick={save} />
            </div>
          </div>
        )
      })}
      {open && media[open.index]?.id === open.id && <Viewer files={media} index={open.index} select={select} />}
    </div>
  )
}
