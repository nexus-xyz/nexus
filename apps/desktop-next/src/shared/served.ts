import type { Transport } from './nexus-kit/protocol/client'

// Servers of the core protocol that run in this app: the person's own agent (nexus-agent) and the cloud over REST
// (cloud-read).

/** What a server in this app offers a connection. */
export interface Served {
  connect(send: (frame: string) => void, close: (code: number) => void): { receive(frame: string): void; end(): void }
}

/** For a client in the same process. */
export const servedTransport = (server: () => Promise<Served | undefined>): Transport => ({
  open(events) {
    let end = () => {}
    let receive: ((text: string) => void) | undefined
    let over = false
    void server().then((found) => {
      if (over) return
      if (!found) return events.closed(1008)
      const link = found.connect((text) => !over && events.text(text), (code) => (link.end(), !over && ((over = true), events.closed(code))))
      ;({ receive, end } = link)
      events.open()
    })
    return { send: (text) => receive?.(text), close: () => ((over = true), end()) }
  },
})
