import { afterAll, expect, it } from 'vitest'
import WebSocket, { WebSocketServer } from 'ws'
import { goneFolder, projectFolders, readFolder, searchMessages } from './folder'
import { v1Call } from './local'

// A service that speaks version 1 as the real one does: the hello's token first, then one reply per request.
const server = new WebSocketServer({ port: 0, host: '127.0.0.1' })
afterAll(() => server.close())
const asked: unknown[] = []
server.on('connection', (socket) => {
  let said = false
  socket.on('message', (data) => {
    const frame = JSON.parse(String(data))
    if (!said) {
      if (frame.hello?.token !== 'right' || frame.hello?.protocol !== 1) return socket.send(JSON.stringify({ error: 'Wrong token.' }))
      said = true
      return socket.send(JSON.stringify({ hello: { protocol: 1 } }))
    }
    asked.push([frame.call, frame.args])
    socket.send(JSON.stringify({ event: 'wb:overview', payload: {} }))
    const answers: Record<string, unknown> = {
      wb_project_claude_trust: { found: { hooks: 3, allowed: 2, mcpServers: 1, other: false }, opencode: { hooks: 0 } },
      wb_project_memory_sharing: 'repository',
    }
    socket.send(JSON.stringify(frame.call in answers ? { id: frame.id, ok: answers[frame.call] } : { id: frame.id, error: 'No such command.' }))
  })
})
const call =
  (token: string) =>
  <T>(name: string, args: Record<string, unknown>) =>
    v1Call(new WebSocket(`ws://127.0.0.1:${(server.address() as { port: number }).port}/`), token, name, args) as Promise<T>

it('reads a folder never answered for, with what trusting it would turn on', async () => {
  expect(await readFolder(call('right'), 'prj_1')).toEqual({ trusted: null, turnsOn: { claude: '3 hooks, 2 pre-approved commands, 1 MCP server' }, memory: 'repository' })
  expect(asked).toContainEqual(['wb_project_claude_trust', { projectId: 'prj_1' }])
})

it('says what the service refused', async () => {
  await expect(call('wrong')('wb_project_claude_trust', {})).rejects.toThrow('Wrong token.')
  await expect(call('right')('wb_nothing', {})).rejects.toThrow('No such command.')
})

it('reads the message search without the engine’s marks around the words', async () => {
  const call = <T>() => Promise.resolve([{ threadId: 't_1', seq: 4, snippet: 'the \u0002price\u0003Of\n function' }] as T)
  expect(await searchMessages(call, 'price')).toEqual([{ session: 't_1', seq: 4, snippet: 'the priceOf function' }])
})

it('finds a folder that is gone without waiting for the agents', async () => {
  const projects = [{ id: 'here', path: process.cwd() }, { id: 'gone', path: '/no/such/folder' }]
  // The full answer comes only when every agent has said its models. One that hangs never lets it come.
  const call = <T>(_name: string, args: Record<string, unknown>) => (args.sessionsOnly ? Promise.resolve({ projects } as T) : new Promise<T>(() => {}))
  expect(await goneFolder(call, 'gone')).toBe('/no/such/folder')
  expect(await goneFolder(call, 'here')).toBeNull()
  expect(await projectFolders(call)).toEqual({ here: process.cwd(), gone: '/no/such/folder' })
})
