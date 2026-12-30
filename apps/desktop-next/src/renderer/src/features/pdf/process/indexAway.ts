import type { PdfHead } from '@/models/workbench/files'
import { platform } from '@/services/platform'
import { access } from './access'
import { answer, createFrame } from './host'
import { fromReader, type Index } from './protocol'
import { readerIs } from './readers'

/** Not the reader's: the process of one is never that of the other. */
const origin = 'app://pdf-index'

/**
 * Indexes a file in a frame that is not shown, so in a process of its own and not in the app's page: pdf.js leaves
 * hundreds of MB behind, and a process gives them all back when it ends. False when a reader opened before it was done.
 */
export async function indexAway(source: PdfHead, signal: AbortSignal): Promise<boolean> {
  await readerIs(false, signal)
  if (signal.aborted) return false
  const request = access(source, '')
  const frame = createFrame(origin + '/pdf-index.html')
  frame.hidden = true
  const over = new AbortController()
  let port: MessagePort | undefined
  try {
    return await new Promise<boolean>(done => {
      signal.addEventListener('abort', () => done(false), { signal: over.signal })
      void readerIs(true, over.signal).then(() => done(false))
      // A file that breaks its process is not tried again.
      frame.onerror = () => done(true)
      frame.onload = () => {
        const { port1, port2 } = new MessageChannel()
        port = port1
        port1.onmessage = ({ data }) => {
          if (!fromReader(data, source)) return
          if (data.kind === 'indexed' || data.kind === 'failed') return done(true)
          // Its own records only: nothing that a person wrote.
          if (data.kind === 'block' || (data.kind === 'call' && (data.method === 'app.pdf.cacheGet' || data.method === 'app.pdf.cachePut'))) answer(port1, request, data)
        }
        port1.addEventListener('close', () => done(true))
        const { bytes, size, sha256, width, cut, mediaType } = source
        frame.contentWindow!.postMessage({ kind: 'index', os: platform().os, source: { bytes, size, sha256, width, cut, mediaType } } satisfies Index, origin, [port2])
      }
      document.body.append(frame)
    })
  } finally {
    over.abort()
    port?.close()
    frame.remove()
  }
}
