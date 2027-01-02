import { expect, it, vi } from 'vitest'
import type { SocketEvents, Transport } from '@shared/nexus-kit/protocol/client'

// A sign-in that a cloud machine's command asks the app to open (src/main/web/signIn.ts): offered, passed on once, and
// answered with the protocol's own error field when it fails.

vi.mock('./log', () => ({ log() {} }))
const { NewsWatch } = await import('./watch')

function connection() {
  let socket: SocketEvents
  const sent: { hello?: { features: string[] }; call?: string; args?: unknown }[] = []
  const transport: Transport = {
    open(events) {
      socket = events
      queueMicrotask(() => events.open())
      return { send: (text) => sent.push(JSON.parse(text)), close() {} }
    },
  }
  return {
    transport,
    sent,
    async connect() {
      await vi.waitFor(() => expect(sent[0]?.hello).toBeDefined())
      socket.text(JSON.stringify({ hello: { protocol: 2, features: [] } }))
      return sent[0]!.hello!.features
    },
    ask(id: string, args: unknown) {
      socket.text(JSON.stringify({ event: 'uiRequest', payload: { id, feature: 'signIn', session: 's', command: 'open', args } }))
    },
  }
}
const answers = (sent: { call?: string; args?: unknown }[]) => sent.filter((frame) => frame.call === 'answerUiRequest').map((frame) => frame.args)

it('offers sign-in on the cloud, passes a request on once, and sends an error in its own field', async () => {
  const cloud = connection()
  const nexus = connection()
  const tool = vi.fn()
  const watch = new NewsWatch('1', () => cloud.transport, () => {}, tool)
  watch.start('cloud', cloud.transport)
  watch.start('nexus', nexus.transport)
  try {
    expect(await cloud.connect()).toContain('signIn')
    expect(await nexus.connect()).not.toContain('signIn')
    const args = { url: 'https://github.com/login/device', site: 'github.com', callback: { port: 8000, path: '/cb' } }
    cloud.ask('one', args)
    // After a reconnect the host sends it again.
    cloud.ask('one', args)
    await vi.waitFor(() => expect(tool).toHaveBeenCalledOnce())
    expect(tool).toHaveBeenCalledWith({ kind: 'tool', feature: 'signIn', id: 'one', session: 's', tool: 'open', args })
    watch.answer('one', undefined, 'The person closed the sign-in tab before the sign-in finished.')
    await vi.waitFor(() => expect(answers(cloud.sent)).toEqual([{ request: 'one', error: 'The person closed the sign-in tab before the sign-in finished.' }]))
    cloud.ask('two', { url: 'https://example.com/' })
    watch.answer('two', {})
    await vi.waitFor(() => expect(answers(cloud.sent)).toContainEqual({ request: 'two', answer: {} }))
  } finally {
    watch.stop('cloud')
    watch.stop('nexus')
  }
})
