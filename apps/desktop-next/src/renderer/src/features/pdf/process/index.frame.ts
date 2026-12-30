import { indexPdf } from '../read/arrivalIndex'
import { PdfSource } from '../source'
import { connect } from './platform'
import { fromPane, type Index, type ToPane } from './protocol'

/** Nobody sees this frame, and it goes when a reader comes: it asks for no idle moment. */
const now = () => Promise.resolve()

async function index(port: MessagePort, { os, source: head }: Index) {
  const send = (message: ToPane) => port.postMessage(message)
  const bridge = connect(os, send)
  port.onmessage = ({ data }) => {
    if (fromPane(data) && data.kind === 'answer') bridge.answer(data)
  }
  const source = new PdfSource({ ...head, block: bridge.block })
  try {
    const bytes = await source.whole()
    source.close()
    await indexPdf(bytes, head.sha256, new AbortController().signal, now)
    send({ kind: 'indexed' })
  } catch {
    send({ kind: 'failed' })
  }
}

function receive(event: MessageEvent) {
  const port = event.ports[0]
  if (event.origin !== 'app://nexus' || event.source !== parent || !port || !fromPane(event.data) || event.data.kind !== 'index') return
  window.removeEventListener('message', receive)
  void index(port, event.data)
}
window.addEventListener('message', receive)
