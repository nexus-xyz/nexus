import type { Page } from 'playwright-core'

/** One call to the engine on a connection of the page's own. */
export const asker = (page: Page) => (call: string, args: object) =>
  page.evaluate(
    ({ call, args }) =>
      new Promise<unknown>((resolve, reject) => {
        const { port1, port2 } = new MessageChannel()
        port1.onmessage = ({ data }) => {
          const frame = JSON.parse(data as string) as { hello?: unknown; id?: number; ok?: unknown; error?: unknown }
          if (frame.hello) return port1.postMessage(JSON.stringify({ id: 1, call, args }))
          if (frame.id !== 1) return
          port1.close()
          if (frame.error) reject(new Error(JSON.stringify(frame.error)))
          else resolve(frame.ok)
        }
        window.postMessage({ kind: 'nexus:core-connect', server: 'local' }, '*', [port2])
        port1.postMessage(JSON.stringify({ hello: { protocol: 2, client: { name: 'core-check', version: '1' }, features: [] } }))
      }),
    { call, args },
  )
