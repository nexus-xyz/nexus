import { afterEach, expect, it, vi } from 'vitest'
import { readMessage } from '@shared/rest/board/calls'
import { cue } from '@/models/cue'
import { navigate } from '@/models/navigation'
import { useNotices } from '@/models/notices'
import { resetScope } from '@/models/scope'
import { queryClient } from '@/services/query'
import { ring } from './notifications'

vi.mock('@/services/platform', () => ({ platform: () => ({ has: { desktop: false } }) }))
vi.mock('@/models/cue', () => ({ cue: vi.fn(), soundsOn: () => false }))
vi.mock('@/models/navigation', () => ({
  navigate: vi.fn(),
  useNavigation: { getState: () => ({ route: { name: 'channel', params: { channel: 'general', thread: 'here' } } }) },
}))

const reply = readMessage({ id: 'm1', channel: 'general', re: 'away', by: { actor: 'ana' }, text: 'Hi\n@[nexus:user:1]' })

afterEach(() => {
  vi.unstubAllGlobals()
  vi.clearAllMocks()
  resetScope()
})

it('skips what is on screen and keeps just the latest preview and link per conversation', () => {
  vi.stubGlobal('document', { hidden: false })
  queryClient.setQueryData(['board', 'open'], { people: [{ actor: 'ana', name: 'Ana' }, { actor: 'nexus:user:1', handle: 'sam' }] })
  ring({ ...reply, re: null })
  ring({ ...reply, re: 'here' })
  expect(cue).not.toHaveBeenCalled()
  ring(reply)
  expect(cue).toHaveBeenCalledExactlyOnceWith('message')
  expect(useNotices.getState()).toMatchObject([{ title: 'Ana in #general', description: 'Hi @sam' }])
  ring({ ...reply, id: 'm2', text: '' })
  expect(useNotices.getState()).toMatchObject([{ description: 'Sent a file' }])
  useNotices.getState()[0]!.action!.run()
  expect(navigate).toHaveBeenCalledWith('channel', { channel: 'general', thread: 'away', message: 'm2' })
})

it('a background tab needs opt-in, respects mute, and never opens a message in another account', () => {
  vi.stubGlobal('document', { hidden: true })
  vi.stubGlobal('window', { focus: vi.fn() })
  const getItem = vi.fn()
  vi.stubGlobal('localStorage', { getItem })
  const shown = { onclick: vi.fn(), close: vi.fn() }
  const notice = vi.fn(function () { return shown })
  vi.stubGlobal('Notification', Object.assign(notice, { permission: 'granted' }))
  ring(reply)
  expect(notice).not.toHaveBeenCalled()
  getItem.mockReturnValue('on')
  ring(reply)
  expect(notice).toHaveBeenCalledExactlyOnceWith('Workspace member in #general', expect.objectContaining({ silent: true }))
  expect(cue).not.toHaveBeenCalled()
  expect(useNotices.getState()).toEqual([])
  resetScope()
  shown.onclick()
  expect(navigate).not.toHaveBeenCalled()
})
