import { ipcRenderer } from 'electron'
import { isFromFilm } from '@shared/film/messages'

// The window talks directly to this renderer. Keep its end in the isolated world so a handoff
// can revoke it, and remember the last confirmed frame even when the view goes to sleep.
let disconnect = () => {}
let pause = () => {}
window.addEventListener('pagehide', () => disconnect(), { once: true })
let frozen = false
ipcRenderer.on('film-pause', (_event, hold: unknown) => {
  if (hold === true) frozen = true
  pause()
})
ipcRenderer.on('film-unfreeze', () => { frozen = false })

ipcRenderer.on('film-port', (event, to: unknown) => {
  const [port] = event.ports
  if (!process.isMainFrame || location.protocol !== 'film:') return port?.close()
  if (to === 'main' && port) {
    window.postMessage({ kind: 'nexus:film-port', to }, location.origin, [port])
    return
  }
  if (to !== 'window') return port?.close()
  disconnect()
  if (!port) return
  const { port1, port2 } = new MessageChannel()
  pause = () => port1.postMessage({ kind: 'pause' })
  if (frozen) pause()
  port.onmessage = ({ data }) => {
    if (!frozen || data?.kind === 'pause') port1.postMessage(data)
  }
  port1.onmessage = ({ data }) => {
    if (!isFromFilm(data)) return
    if (frozen && data.kind === 'clock' && data.playing) return pause()
    try {
      port.postMessage(data)
      if (data.kind === 'clock') {
        const { kind, revision, frame, rate, playing, waiting, sent, seq } = data
        ipcRenderer.send('film-clock', { kind, revision, frame, rate, playing, waiting, sent, seq })
      }
    } catch {
      // A page can attach a value that the port cannot copy.
    }
  }
  const close = () => {
    if (disconnect !== close) return
    pause()
    disconnect = () => {}
    pause = () => {}
    port.close()
    port1.close()
  }
  disconnect = close
  port.addEventListener('close', close)
  port1.addEventListener('close', close)
  window.postMessage({ kind: 'nexus:film-port', to }, location.origin, [port2])
})
