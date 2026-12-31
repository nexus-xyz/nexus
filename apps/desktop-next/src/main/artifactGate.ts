import { createServer } from 'node:http'
import { connect, type Socket } from 'node:net'

// The proxy of the window's session (./artifactNet.ts). It opens a tunnel only to an allowed `host:port`, and only the
// way the computer would go there: straight, or through the computer's own HTTP proxy. It refuses every other tunnel,
// and drops a plain request: a page gets no answer from it, as from the proxy that is not there.

/** One way to a host, from a proxy list as Chromium writes it: `DIRECT`, or the HTTP proxy at `host:port`. */
export type Hop = 'direct' | { host: string; port: number }

const WAIT = 10_000

/** The ways in a Chromium proxy list, such as `PROXY corp:8080;DIRECT`. It skips the kinds the gate cannot use. */
export function hopsOf(list: string): Hop[] {
  return list.split(';').flatMap((entry): Hop[] => {
    const [kind, server] = entry.trim().split(/\s+/)
    if (kind?.toUpperCase() === 'DIRECT') return ['direct']
    const target = kind?.toUpperCase() === 'PROXY' && server ? targetOf(server) : null
    return target ? [target] : []
  })
}

/** Whether the computer goes straight to a host whose proxy list is `list`. */
export const goesDirect = (list: string) => hopsOf(list)[0] === 'direct'

/** `host:port` as a CONNECT request names it, or null. */
export function targetOf(value: string): { host: string; port: number } | null {
  const [, host, digits] = /^([a-z0-9.-]+|\[[0-9a-f:.]+\]):(\d{1,5})$/i.exec(value) ?? []
  const port = Number(digits)
  return host && port > 0 && port < 65_536 ? { host: host.toLowerCase(), port } : null
}

/** Starts the gate on this computer, and answers its port. `route` answers the computer's proxy list for an address. */
export function startGate(allowed: (target: string) => boolean, route: (url: string) => Promise<string>): Promise<number> {
  const server = createServer((request) => request.socket.destroy())
  server.on('connect', (request, client: Socket, head: Buffer) => {
    client.on('error', () => client.destroy())
    const target = targetOf(request.url ?? '')
    if (!target || !allowed(`${target.host}:${target.port}`)) return refuse(client, 403)
    void route(`https://${target.host}:${target.port}/`)
      .then(async (list) => {
        for (const hop of hopsOf(list)) {
          const upstream = await open(hop, target).catch(() => null)
          if (!upstream) continue
          if (client.destroyed) return void upstream.destroy()
          upstream.on('error', () => client.destroy())
          client.on('close', () => upstream.destroy())
          upstream.on('close', () => client.destroy())
          client.write('HTTP/1.1 200 Connection Established\r\n\r\n')
          if (head.length) upstream.write(head)
          upstream.pipe(client).pipe(upstream)
          return
        }
        refuse(client, 502)
      })
      .catch(() => refuse(client, 502))
  })
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      server.unref()
      resolve((server.address() as { port: number }).port)
    })
  })
}

const refuse = (client: Socket, status: 403 | 502) =>
  client.end(`HTTP/1.1 ${status} ${status === 403 ? 'Forbidden' : 'Bad Gateway'}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n`)

/** A socket to `target` along `hop`: straight, or a tunnel through an HTTP proxy. */
function open(hop: Hop, target: { host: string; port: number }): Promise<Socket> {
  const via = hop === 'direct' ? target : hop
  return new Promise((resolve, reject) => {
    const socket = connect(via.port, via.host)
    const fail = (error: Error) => (socket.destroy(), reject(error))
    socket.setTimeout(WAIT, () => fail(new Error('timed out')))
    socket.once('error', fail)
    socket.once('connect', () => {
      if (hop === 'direct') return done()
      const name = `${target.host}:${target.port}`
      socket.write(`CONNECT ${name} HTTP/1.1\r\nHost: ${name}\r\n\r\n`)
      let answer = Buffer.alloc(0)
      const read = (chunk: Buffer) => {
        answer = Buffer.concat([answer, chunk])
        const end = answer.indexOf('\r\n\r\n')
        if (end < 0) return answer.length > 16_384 && fail(new Error('answer too long'))
        socket.off('data', read)
        // Bytes after the answer belong to the tunnel: keep them until it is piped.
        socket.pause()
        if (!/^HTTP\/1\.[01] 200 /.test(answer.subarray(0, end).toString('latin1'))) return fail(new Error('proxy refused'))
        if (answer.length > end + 4) socket.unshift(answer.subarray(end + 4))
        done()
      }
      socket.on('data', read)
    })
    function done() {
      socket.setTimeout(0)
      socket.off('error', fail)
      resolve(socket)
    }
  })
}
