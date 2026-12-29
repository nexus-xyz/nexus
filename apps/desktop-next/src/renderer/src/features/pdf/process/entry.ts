import { start } from './frame'
import { fromPane } from './protocol'

function receive(event: MessageEvent) {
  const port = event.ports[0]
  if (event.origin !== 'app://nexus' || event.source !== parent || !port || !fromPane(event.data) || event.data.kind !== 'open') return
  window.removeEventListener('message', receive)
  start(port, event.data)
}
window.addEventListener('message', receive)
