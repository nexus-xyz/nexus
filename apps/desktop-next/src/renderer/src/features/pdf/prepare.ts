import { prefetchPdfSource } from '@/models/workbench/files'
import { PdfSource } from './source'
import { call } from '@/services/platform'
import { readingOf, within } from './reading'
import { lettered } from './read/letters'
import { paint } from './read/paint'

const PREPARE_KEEP_MS = 2_000
const PREPARE_MAX_BYTES = 64 * 1024 ** 2
// Bound the allocation even for an unusually tall page.
const PREPARE_MAX_PIXELS = 8 * 1024 ** 2

interface Slot {
  session: string
  path: string
  file: string
  timer: ReturnType<typeof setTimeout>
  close?: () => void
  ready?: { sha256: string; bitmap: ImageBitmap }
}
let slot: Slot | undefined

export function drop(path: string) {
  if (!slot || slot.path !== path) return
  const old = slot
  slot = undefined
  clearTimeout(old.timer)
  old.ready?.bitmap.close()
  old.close?.()
}

export function take(path: string, sha256: string, file?: string) {
  if (!slot || slot.path !== path || (file && slot.file !== file)) return
  const ready = slot.ready
  if (!ready) {
    // Book now owns the open. Stop competing with it for the same page.
    drop(path)
    return
  }
  if (ready.sha256 !== sha256) return
  slot.ready = undefined
  drop(path)
  return ready.bitmap
}

export function prepare(session: string, path: string, paneWidth: number, file = session + '/' + path) {
  if (slot?.session === session && slot.path === path && slot.file === file) return
  if (slot) drop(slot.path)
  const entry: Slot = { session, path, file, timer: setTimeout(() => drop(path), PREPARE_KEEP_MS) }
  slot = entry
  void draw(entry, paneWidth).catch(() => {
    // A speculative failure leaves error reporting to the normal open.
    if (slot === entry) drop(path)
  })
}

async function draw(entry: Slot, width: number) {
  const { session, path, file } = entry
  const [data, kept, { openPdf }] = await Promise.all([
    prefetchPdfSource(session, path),
    call('app.pdf.reading', { file }).catch(() => null),
    import('./file'),
  ])
  const reading = readingOf(kept)
  if (slot !== entry || data.cut || data.size > PREPARE_MAX_BYTES || reading.spot.down || width <= 0) return
  const source = new PdfSource(data)
  const document = openPdf(source)
  entry.close = () => {
    document.close()
    source.close()
  }
  try {
    const pdf = await document.pdf
    if (slot !== entry) return
    const page = await pdf.getPage(within(reading.spot, pdf.numPages).page)
    if (slot !== entry) return
    const unit = page.getViewport({ scale: 1 })
    const scale = Math.min(width * window.devicePixelRatio / unit.width, Math.sqrt(PREPARE_MAX_PIXELS / (unit.width * unit.height)))
    const viewport = page.getViewport({ scale })
    const w = Math.floor(viewport.width)
    const h = Math.floor(viewport.height)
    if (!(w > 0 && h > 0 && w * h <= PREPARE_MAX_PIXELS)) return
    const canvas = lettered(window.document.createElement('canvas'))
    canvas.width = w
    canvas.height = h
    await page.render({ canvas, viewport }).promise
    if (slot !== entry) return
    paint(canvas, reading.theme)
    const bitmap = await createImageBitmap(canvas)
    canvas.width = canvas.height = 0
    if (slot === entry) entry.ready = { sha256: data.sha256, bitmap }
    else bitmap.close()
  } finally {
    if (slot === entry) {
      entry.close()
      entry.close = undefined
    }
  }
}
