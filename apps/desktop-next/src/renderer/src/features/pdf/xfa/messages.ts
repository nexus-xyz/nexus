const MAX_LINK = 2000
const DRAW_TIMEOUT = 10_000

export function webLink(value: unknown): value is string {
  if (typeof value !== 'string' || value.length > MAX_LINK || !/^https?:\/\//i.test(value) || !URL.canParse(value)) return false
  const url = new URL(value)
  return !url.username && !url.password
}

export function message(data: unknown) {
  if (!data || typeof data !== 'object' || !('kind' in data)) return
  switch (data.kind) {
    case 'ready':
    case 'failed':
      return data.kind
    case 'drawn':
      if ('pages' in data && typeof data.pages === 'number' && Number.isSafeInteger(data.pages) && data.pages > 0) return 'drawn'
      break
    case 'link':
      if ('url' in data && webLink(data.url)) return 'link'
      break
    case 'found':
      if ('current' in data && 'total' in data && typeof data.current === 'number' && typeof data.total === 'number' &&
        Number.isSafeInteger(data.current) && Number.isSafeInteger(data.total) && data.current >= 0 && data.current <= data.total) return 'found'
  }
}

export function connect(frame: Window, send: (port: MessagePort) => void, show: (drawn: boolean) => void, link: (url: string) => void) {
  let port: MessagePort | undefined
  let drawn = false
  const stop = () => {
    window.removeEventListener('message', ready)
    clearTimeout(timer)
    if (port) {
      port.onmessage = null
      port.close()
    }
  }
  const fail = () => {
    stop()
    show(false)
  }
  const ready = (event: MessageEvent) => {
    if (event.source !== frame || event.origin !== 'null' || message(event.data) !== 'ready') return
    window.removeEventListener('message', ready)
    const channel = new MessageChannel()
    port = channel.port1
    port.onmessage = ({ data }) => {
      switch (message(data)) {
        case 'failed':
          return fail()
        case 'drawn':
          clearTimeout(timer)
          drawn = true
          show(true)
          break
        case 'link':
          if (drawn) link(data.url)
      }
    }
    frame.postMessage({ kind: 'open' }, '*', [channel.port2])
    send(port)
  }
  const timer = setTimeout(fail, DRAW_TIMEOUT)
  window.addEventListener('message', ready)
  return stop
}
