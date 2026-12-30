import { notify } from '@/models/notices'
import { printProgress } from './printProgress'
import { call } from '@/services/platform'
import { PrintPageError, type Sheet } from './printData'

function failed(reason: 'locked' | 'forbidden' | 'failed', outside?: () => void, page?: number) {
  if (reason === 'forbidden') return notify("Couldn't print", { tone: 'error', description: "This PDF doesn't allow printing." })
  const action = reason === 'locked'
    ? 'This PDF is password protected.' + (outside ? ' Open it in the default app to print it.' : '')
    : outside ? 'Try again, or open the PDF in the default app.' : 'Try again.'
  const description = page ? `Couldn't draw page ${page}. ${action}` : action
  notify("Couldn't print", { tone: 'error', description, ...(outside && { action: { label: 'Open in default app', run: outside } }) })
}

interface ReaderPress {
  frame: HTMLIFrameElement
  current(): HTMLIFrameElement | undefined
}

// A press in a child activates the host page too. It does not tell the host which command was pressed.
// Share the limit across readers so that replacing a frame cannot buy another three starts.
let starts = 0
let watching = false
function active() {
  if (navigator.userActivation?.isActive) return true
  starts = 0
  return false
}

function watchPress() {
  watching = active()
  if (watching) requestAnimationFrame(watchPress)
}

function recent({ frame, current }: ReaderPress) {
  return active() && frame.isConnected && frame === current() && frame === document.activeElement && document.hasFocus()
}

export type Send = (page: number, sheet: Sheet) => Promise<void>
export interface Job {
  pages: number
  left?: number
  draw(send: Send, signal: AbortSignal): Promise<void>
}
type Prepare = (signal: AbortSignal) => Promise<Job | 'locked' | 'forbidden' | 'failed'>

async function foreground(signal: AbortSignal) {
  if (document.hasFocus()) return
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => end(new Error('Window still in background')), 600_000)
    const focus = () => { if (document.hasFocus()) end() }
    // Only the child gets the focus event when the reader frame has the keyboard.
    const check = setInterval(focus, 250)
    const cancel = () => end(signal.reason)
    function end(error?: unknown) {
      clearTimeout(timer)
      clearInterval(check)
      signal.removeEventListener('abort', cancel)
      window.removeEventListener('focus', focus)
      if (error) reject(error)
      else resolve()
    }
    window.addEventListener('focus', focus)
    signal.addEventListener('abort', cancel, { once: true })
  })
}

/** The host owns the job, including the file name and the lock across all windows. */
export async function printPdf(path: string, prepare: Prepare, outside?: () => void, from?: ReaderPress, owner?: AbortSignal) {
  if (from && !recent(from)) return
  const run = async () => {
    if (owner?.aborted) return
    if (from) {
      if (!recent(from)) return
      if (starts >= 3) return notify("Couldn't print. Try again in a moment.", { tone: 'error' })
      starts++
      if (!watching) watchPress()
    }
    const id = crypto.randomUUID()
    const progress = printProgress(id)
    const name = path.split(/[\\/]/).at(-1)!.replace(/\.(tex|ltx)$/i, '.pdf')
    const deadline = new AbortController()
    const signal = AbortSignal.any([deadline.signal, progress.signal, ...(owner ? [owner] : [])])
    const stopped = Promise.withResolvers<never>()
    const checkEdition = () => {
      signal.throwIfAborted()
      if (from && (!from.frame.isConnected || from.current() !== from.frame)) throw new Error('The PDF changed')
    }
    const stop = () => stopped.reject(signal.reason)
    signal.addEventListener('abort', stop, { once: true })
    const expire = () => deadline.abort(new Error('Print reader stopped responding'))
    let timer = setTimeout(expire, 60_000)
    let started = false
    try {
      const job = await Promise.race([prepare(signal), stopped.promise])
      checkEdition()
      if (typeof job === 'string') return failed(job, outside)
      const { pages } = job
      progress.page(1, pages)
      let sent = 0
      const drawing = job.draw(async (page, { width, height, data }) => {
        checkEdition()
        if (page !== sent + 1 || page > pages) throw new Error('Unexpected print page')
        // Main renews its own deadline as each picture decodes on the last call.
        if (page === pages) clearTimeout(timer)
        started = true
        const result = await call('app.pdf.print', { kind: 'page', id, name, page, pages, width, height, data })
        if (result !== 'ready') throw new Error('Print window unavailable')
        checkEdition()
        clearTimeout(timer)
        timer = setTimeout(expire, 60_000)
        sent++
        if (sent < pages) progress.page(sent + 1, pages)
      }, signal)
      await Promise.race([drawing, stopped.promise])
      clearTimeout(timer)
      checkEdition()
      if (!sent || sent !== pages) throw new Error('Incomplete document')
      await foreground(signal)
      checkEdition()
      signal.removeEventListener('abort', stop)
      progress.dialog()
      const result = await call('app.pdf.print', { kind: 'finish', id })
      started = false
      if (result === 'failed') return failed('failed', outside)
      const { left } = job
      if (result === 'printed' && left) notify(left === 1 ? "1 note isn't on a page, so it wasn't printed" : `${left} notes aren't on a page, so they weren't printed`)
    } catch (error) {
      if (!progress.signal.aborted) throw error
    } finally {
      clearTimeout(timer)
      signal.removeEventListener('abort', stop)
      deadline.abort()
      progress.close()
      if (started) await call('app.pdf.print', { id, kind: 'cancel' }).catch(() => {})
    }
  }
  try {
    await navigator.locks.request('nexus.print.pdf', { ifAvailable: true }, lock =>
      lock ? run() : notify("Another PDF is printing. Try again when it's done."))
  } catch (error) {
    failed('failed', owner?.aborted ? undefined : outside, error instanceof PrintPageError ? error.page : undefined)
  }
}
