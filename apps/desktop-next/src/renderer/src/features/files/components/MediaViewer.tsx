import { useQuery } from '@tanstack/react-query'
import { ChevronLeft, ChevronRight, Download, PanelRight, X } from 'lucide-react'
import { failed } from '@/models/notices'
import { openTool } from '@/models/pane'
import { findFile, openFile, useFile, VIDEO } from '@/models/workbench/files'
import { sayError } from '@/models/workbench/server'
import { call } from '@/services/platform'
import { IconButton, Modal } from '@/ui'
import { ImagePreview, VideoPreview } from './Previews'

export interface ShownMedia {
  session: string
  paths: readonly string[]
  at: number
  move(at: number): void
  close(): void
}

/** What the save dialog of this app takes. */
const MOST = 28 * 1024 * 1024
const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)

const base64 = (bytes: Uint8Array) =>
  new Promise<string>((done, stop) => {
    const reader = new FileReader()
    reader.onload = () => done((reader.result as string).split(',')[1] ?? '')
    reader.onerror = () => stop(reader.error ?? new Error("The file couldn't be read."))
    reader.readAsDataURL(new Blob([bytes as BlobPart]))
  })

/** A video or a picture that an answer names, at full size, with the ones before and after it. */
export function MediaViewer({ session, paths, at, move, close }: ShownMedia) {
  const path = paths[at]!
  const name = nameOf(path)
  const found = useQuery({ queryKey: ['workbench', session, 'peek', path], queryFn: () => findFile(session, path), staleTime: 2_000, gcTime: 60_000 }).data
  const step = (by: number) => move((at + by + paths.length) % paths.length)
  return (
    <Modal title={name} onClose={close} className="top-1/2 flex h-[min(720px,calc(100vh-64px))] w-[min(960px,calc(100vw-48px))] -translate-y-1/2 flex-col">
      <div
        data-autofocus
        tabIndex={-1}
        className="flex min-h-0 flex-1 flex-col outline-none"
        onKeyDown={(e) => {
          // In the video itself the arrows go back and forward in time.
          if (paths.length < 2 || e.target instanceof HTMLVideoElement) return
          if (e.key === 'ArrowLeft') step(-1)
          else if (e.key === 'ArrowRight') step(1)
        }}
      >
        <div className="flex items-center gap-2 px-3 py-2 text-sm">
          <span className="min-w-0 truncate text-foreground">{name}</span>
          {paths.length > 1 && (
            <span className="shrink-0 text-faint">
              {at + 1} of {paths.length}
            </span>
          )}
          <span className="flex-1" />
          {paths.length > 1 && <IconButton icon={ChevronLeft} label="Previous" onClick={() => step(-1)} />}
          {paths.length > 1 && <IconButton icon={ChevronRight} label="Next" onClick={() => step(1)} />}
          {found ? <Save session={session} path={found} name={name} /> : <IconButton icon={Download} label="Download" disabled />}
          <IconButton
            icon={PanelRight}
            label="Open in Files"
            disabled={!found}
            onClick={() => {
              if (!found) return
              close()
              openFile(session, found, { pin: true })
              openTool(session, 'files')
            }}
          />
          <IconButton icon={X} label="Close" onClick={close} />
        </div>
        <div className="min-h-0 flex-1">{found ? <Shown key={found} session={session} path={found} /> : <Words>Loading…</Words>}</div>
      </div>
    </Modal>
  )
}

const Words = ({ children, why }: { children: string; why?: string }) => (
  <div className="flex h-full flex-col items-center justify-center gap-1 p-4 text-center text-sm">
    <p className="text-foreground">{children}</p>
    {why && <p className="selectable text-muted-foreground">{why}</p>}
  </div>
)

function Save({ session, path, name }: { session: string; path: string; name: string }) {
  const { data } = useFile(session, path)
  const big = !!data && (data.cut || data.size > MOST)
  const save = async () => void (await call('app.saveFile', { name, data: await base64(data!.bytes) }))
  return <IconButton icon={Download} label={big ? 'Too big to download here' : 'Download'} disabled={!data} aria-disabled={big || undefined} className="aria-disabled:opacity-40" onClick={big ? undefined : () => void save().catch(failed("Couldn't save the file"))} />
}

function Shown({ session, path }: { session: string; path: string }) {
  const { data, error } = useFile(session, path)
  const video = VIDEO.test(path)
  if (error) return <Words why={sayError(error)}>{`Couldn't open this ${video ? 'video' : 'picture'}.`}</Words>
  if (!data) return <Words>{video ? 'Loading video…' : 'Loading…'}</Words>
  if (data.cut) return <Words>{`This ${video ? 'video' : 'picture'} is too big to show here.`}</Words>
  return video ? <VideoPreview path={path} bytes={data.bytes} /> : <ImagePreview path={path} bytes={data.bytes} />
}
