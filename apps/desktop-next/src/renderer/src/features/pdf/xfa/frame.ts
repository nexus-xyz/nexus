import { getDocument, XfaLayer } from 'pdfjs-dist'
import * as worker from 'pdfjs-dist/build/pdf.worker.min.mjs'
import 'pdfjs-dist/web/pdf_viewer.css'
import { BundledAssets } from './assets'
import { type Page, renderPage } from './layer'

// The frame cannot start workers or fetch assets. Keep the engine and its tables in its module graph.
Object.assign(globalThis, { pdfjsWorker: worker })

async function draw(port: MessagePort, data: Uint8Array, password?: string) {
  const options = { data, password, enableXfa: true, isEvalSupported: false, useWorkerFetch: false, BinaryDataFactory: BundledAssets, verbosity: 0 }
  const pdf = await getDocument(options).promise
  const pages = (pdf.allXfaHtml as { children: Page[] } | null)?.children
  if (!pdf.isPureXfa || !pages?.length) throw new Error('No form')
  const pending = new Map<Element, Page>()
  const paint = (slot: Element, page: Page) => {
    const layer = document.createElement('div')
    renderPage(page, layer, (url) => port.postMessage({ kind: 'link', url }))
    slot.append(layer)
  }
  const observer = new IntersectionObserver((entries) => {
    for (const { target, isIntersecting } of entries) {
      const page = pending.get(target)
      if (!isIntersecting || !page) continue
      observer.unobserve(target)
      pending.delete(target)
      try {
        paint(target, page)
      } catch {
        observer.disconnect()
        port.postMessage({ kind: 'failed' })
        return
      }
    }
  }, { rootMargin: '100% 0px' })
  for (const [index, page] of pages.entries()) {
    const slot = document.createElement('section')
    const { width, height } = XfaLayer.getPageViewport(page, {})
    Object.assign(slot.style, { position: 'relative', width: width + 'px', height: height + 'px', margin: 'auto' })
    document.body.append(slot)
    if (!index) paint(slot, page)
    else {
      pending.set(slot, page)
      observer.observe(slot)
    }
  }
  port.postMessage({ kind: 'drawn', pages: pages.length })
}

function receive(event: MessageEvent) {
  const port = event.ports[0]
  if (event.source !== parent || event.origin !== 'app://nexus' || event.data?.kind !== 'open' || !port) return
  window.removeEventListener('message', receive)
  port.onmessage = ({ data }) => {
    port.onmessage = null
    if (!(data?.data instanceof Uint8Array) || (data.password !== undefined && typeof data.password !== 'string')) return
    void draw(port, data.data, data.password).catch(() => port.postMessage({ kind: 'failed' }))
  }
}
window.addEventListener('message', receive)
parent.postMessage({ kind: 'ready' }, 'app://nexus')
