import { expect, it, vi } from 'vitest'
import type { SocketEvents, Transport } from '@shared/nexus-kit/protocol/client'

const build = vi.hoisted(() => ({ VIDEO: true }))
vi.mock('@shared/film/video', () => build)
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
    transport, sent,
    async connect() {
      await vi.waitFor(() => expect(sent[0]?.hello).toBeDefined())
      socket.text(JSON.stringify({ hello: { protocol: 2, features: [] } }))
      return sent[0]!.hello!.features
    },
    ask(feature: string, id: string, command = feature + '_open', session = 's') {
      socket.text(JSON.stringify({ event: 'uiRequest', payload: { id, feature, session, command, args: {} } }))
    },
  }
}

it('keeps Browser but does not offer or forward Video in a default build', async () => {
  build.VIDEO = false
  const local = connection()
  const tool = vi.fn()
  const watch = new NewsWatch('1', () => local.transport, () => {}, tool)
  try {
    watch.start('local', local.transport)
    expect(await local.connect()).toEqual(['browser', 'signIn'])
    local.ask('video', 'film')
    local.ask('browser', 'web')
    await vi.waitFor(() => expect(tool).toHaveBeenCalledWith(expect.objectContaining({ feature: 'browser' })))
    expect(tool).toHaveBeenCalledOnce()
  } finally {
    watch.stop('local')
    build.VIDEO = true
  }
})

it('offers Video locally, ignores cloud Video, and routes one answer to the requesting connection', async () => {
  const local = connection()
  const cloud = connection()
  const tool = vi.fn()
  const watch = new NewsWatch('1', () => local.transport, () => {}, tool)
  watch.start('local', local.transport)
  watch.start('cloud', cloud.transport)
  try {
    expect(await local.connect()).toEqual(['browser', 'video', 'signIn'])
    expect(await cloud.connect()).toEqual(['browser', 'signIn'])
    cloud.ask('video', 'cloud')
    cloud.ask('browser', 'web')
    local.ask('video', 'film')
    local.ask('video', 'film')
    await vi.waitFor(() => expect(tool).toHaveBeenCalledTimes(2))
    expect(tool).toHaveBeenCalledWith({ kind: 'tool', id: 'film', session: 's', feature: 'video', tool: 'video_open', args: {} })
    expect(tool).toHaveBeenCalledWith(expect.objectContaining({ feature: 'browser', id: 'web' }))
    watch.answer('film', { text: 'Intro' })
    await vi.waitFor(() => expect(local.sent).toContainEqual(expect.objectContaining({ call: 'answerUiRequest', args: { request: 'film', answer: { text: 'Intro' } } })))
    expect(cloud.sent.some((frame) => frame.call === 'answerUiRequest')).toBe(false)
    local.ask('video', 'next')
    watch.stop('local')
    expect(tool).toHaveBeenCalledWith({ kind: 'tool-over', id: 'next' })
    watch.answer('next', { text: 'late' })
    expect(local.sent.filter((frame) => frame.call === 'answerUiRequest')).toHaveLength(1)
  } finally {
    watch.stop('local')
    watch.stop('cloud')
  }
})

it('replays an unacknowledged answer without doing the work twice and expires unanswered work', async () => {
  const local = connection()
  const tool = vi.fn()
  const watch = new NewsWatch('1', () => local.transport, () => {}, tool)
  watch.start('local', local.transport)
  try {
    await local.connect()
    local.ask('video', 'waiting')
    watch.answer('waiting', { text: 'Already started' })
    local.ask('video', 'waiting')
    await vi.waitFor(() => expect(local.sent.filter((m) => m.call === 'answerUiRequest')).toHaveLength(2))
    expect(tool).toHaveBeenCalledOnce()
    vi.useFakeTimers()
    local.ask('video', 'lost')
    await vi.advanceTimersByTimeAsync(45_000)
    expect(tool).toHaveBeenLastCalledWith({ kind: 'tool-over', id: 'lost' })
    watch.answer('lost', { text: 'Late' })
    expect(local.sent.filter((m) => m.call === 'answerUiRequest')).toHaveLength(2)
  } finally {
    watch.stop('local')
    vi.useRealTimers()
  }
})

it('only stops the matching Video request on a withdrawal and ignores a late answer', async () => {
  const local = connection()
  const tool = vi.fn()
  const watch = new NewsWatch('1', () => local.transport, () => {}, tool)
  watch.start('local', local.transport)
  try {
    await local.connect()
    local.ask('video', 'one')
    local.ask('video', 'two')
    local.ask('browser', 'web')
    local.ask('video', 'two', 'video_cancel', 'elsewhere')
    local.ask('video', 'web', 'video_cancel')
    local.ask('video', 'one', 'video_cancel')
    local.ask('video', 'one', 'video_cancel')
    expect(tool).toHaveBeenCalledTimes(4)
    expect(tool).toHaveBeenLastCalledWith({ kind: 'tool-over', id: 'one' })
    watch.answer('one', { text: 'late' })
    watch.answer('two', { text: 'still here' })
    await vi.waitFor(() => expect(local.sent.filter((m) => m.call === 'answerUiRequest').map((m) => m.args))
      .toEqual([{ request: 'two', answer: { text: 'still here' } }]))
  } finally {
    watch.stop('local')
  }
})
