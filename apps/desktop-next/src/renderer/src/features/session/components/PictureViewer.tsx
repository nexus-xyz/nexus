import { Check, ChevronLeft, ChevronRight, Copy, Download, X } from 'lucide-react'
import { useState } from 'react'
import { failed } from '@/models/notices'
import type { Picture } from '@/models/sessions'
import { decode } from '@/models/workbench/bytes'
import { call } from '@/services/platform'
import { IconButton, Modal } from '@/ui'
import { named, source } from '../picture'

export interface Shown {
  pictures: readonly Picture[]
  at: number
  move(at: number): void
  close(): void
}

const bytes = (data: string) => Math.floor((data.length * 3) / 4) - (data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0)
const size = (count: number) => (count < 1024 ? `${count} B` : count < 1024 * 1024 ? `${Math.round(count / 1024)} KB` : `${(count / 1024 / 1024).toFixed(1)} MB`)

/** One picture at full size. Left and right step through the message's pictures; Esc or a click outside closes. */
export function PictureViewer({ pictures, at, move, close }: Shown) {
  const [pixels, setPixels] = useState<string>()
  const [copiedAt, setCopiedAt] = useState<number>()
  const copied = copiedAt === at
  const one = pictures[at]!
  const name = named(one, at)
  const step = (by: number) => {
    setPixels(undefined)
    move((at + by + pictures.length) % pictures.length)
  }
  const copy = async () => {
    // The clipboard takes PNG only.
    const raw = decode(one.data!)
    const picture = await createImageBitmap(new Blob([raw], { type: one.type }))
    const canvas = new OffscreenCanvas(picture.width, picture.height)
    canvas.getContext('2d')!.drawImage(picture, 0, 0)
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': await canvas.convertToBlob({ type: 'image/png' }) })])
    setCopiedAt(at)
    setTimeout(() => setCopiedAt((current) => current === at ? undefined : current), 1400)
  }
  return (
    <Modal title={name} onClose={close} className="top-1/2 flex h-[min(720px,calc(100vh-64px))] w-[min(960px,calc(100vw-48px))] -translate-y-1/2 flex-col">
      {/* It takes the focus, so the arrows work at once and no button opens with its tooltip. */}
      <div data-autofocus tabIndex={-1} className="flex min-h-0 flex-1 flex-col outline-none" onKeyDown={(e) => pictures.length > 1 && (e.key === 'ArrowLeft' ? step(-1) : e.key === 'ArrowRight' ? step(1) : undefined)}>
        <div className="flex flex-wrap items-center gap-2 px-3 py-2 text-sm">
          <div className="flex min-w-0 flex-auto items-center gap-2">
            <span className="min-w-0 truncate text-foreground">{name}</span>
            <span className="shrink-0 text-faint">{[pictures.length > 1 && `${at + 1} of ${pictures.length}`, pixels, size(bytes(one.data!))].filter(Boolean).join(' · ')}</span>
          </div>
          <div className="ml-auto flex items-center gap-2">
            {pictures.length > 1 && <IconButton icon={ChevronLeft} label="Previous" onClick={() => step(-1)} />}
            {pictures.length > 1 && <IconButton icon={ChevronRight} label="Next" onClick={() => step(1)} />}
            <IconButton icon={Download} label="Download" onClick={() => void call('app.saveImage', { name, data: one.data! }).catch(failed("Couldn't save the image"))} />
            <IconButton icon={copied ? Check : Copy} label={copied ? 'Copied' : 'Copy'} onClick={() => void copy().catch(failed("Couldn't copy the image"))} />
            <IconButton icon={X} label="Close" onClick={close} />
          </div>
        </div>
        {/* In the middle of the room under the bar, at its own size or smaller: never stretched past it. */}
        <div className="relative min-h-0 flex-1">
          <img
            src={source(one)}
            alt={name}
            draggable={false}
            className="absolute inset-3 top-0 m-auto max-h-[calc(100%-12px)] max-w-[calc(100%-24px)] object-contain"
            onLoad={(e) => setPixels(`${e.currentTarget.naturalWidth} × ${e.currentTarget.naturalHeight}`)}
          />
        </div>
      </div>
    </Modal>
  )
}
