import { beforeEach, describe, expect, it, vi } from 'vitest'
import type * as Core from '@/services/core'
import { defineRoute, navigate, useNavigation } from '@/models/navigation'
import { usePane } from '@/models/pane'
import { settingsSections, tools } from '@/models/registry'
import { useSettings } from '@/models/settings'
import { answer } from './commands'

const sent = vi.hoisted(() => [] as unknown[])
vi.mock('@/services/core', async (actual) => ({
  ...(await actual<typeof Core>()),
  core: () => ({ call: async (call: string, args: unknown) => void sent.push({ call, args }) }),
}))

const View = () => null
defineRoute({ id: 'home', path: '/', title: 'New session', component: View })
defineRoute({ id: 'session', path: '/session/:session', title: 'Session', component: View })
defineRoute({ id: 'settings', path: '/settings', title: 'Settings', component: View })
tools.add({ id: 'changes', label: 'Changes', icon: View as never, component: View })
settingsSections.add({ id: 'appearance', label: 'Appearance', row: 'you', component: View })

beforeEach(() => {
  useNavigation.setState({ route: { name: 'home', params: {} } as never, back: [], forward: [] })
  usePane.setState({ open: {}, drawer: {}, narrow: false, max: {} })
  useSettings.setState({ theme: 'system', seeThrough: 40, blur: 50, zoom: 1, sidebar: true })
})

describe('an agent’s window commands', () => {
  it('read what the window shows', async () => {
    expect(await answer('read', {})).toEqual({ ok: { view: { kind: 'new_session' }, side_pane: false, sidebar: true } })
    navigate('session', { session: 's1' })
    expect(await answer('read', {})).toEqual({ ok: { view: { kind: 'session', id: 's1' }, side_pane: false, sidebar: true } })
  })

  it('open a session, and say whether the view changed', async () => {
    expect(await answer('open_session', { session_id: 's1' })).toEqual({ ok: { view: { kind: 'session', id: 's1' }, changed: true } })
    expect(await answer('open_session', { session_id: 's1' })).toEqual({ ok: { view: { kind: 'session', id: 's1' }, changed: false } })
    expect(await answer('open_session', {})).toMatchObject({ error: { code: 'bad_input' } })
  })

  it('open Settings at a page and its row, by the names GPUI gives them too', async () => {
    expect(await answer('open_settings', { section: 'appearance#motion' })).toEqual({ ok: { view: { kind: 'settings', section: 'appearance#motion' }, changed: true } })
    expect(useNavigation.getState().route).toEqual({ name: 'settings', params: { section: 'appearance', row: 'motion' } })
    expect(await answer('open_settings', { section: 'preferences' })).toMatchObject({ ok: { view: { kind: 'settings', section: 'appearance' } } })
    const refused = await answer('open_settings', { section: 'nowhere' })
    expect(refused).toMatchObject({ error: { code: 'bad_input' } })
    expect(JSON.stringify(refused)).toContain('appearance')
  })

  it('show and hide the side pane of the open session, with what the undo reads', async () => {
    expect(await answer('side_pane', { open: true })).toMatchObject({ error: { code: 'failed' } })
    navigate('session', { session: 's1' })
    expect(await answer('side_pane', { open: true })).toEqual({ ok: { open: true, changed: true } })
    expect(await answer('side_pane', { open: true })).toEqual({ ok: { open: true, changed: false } })
    expect(await answer('side_pane', {})).toEqual({ ok: { open: false, changed: true } })
  })

  it('set a setting of the allowlist, and answer the value it had for the undo', async () => {
    expect(await answer('set_setting', { key: 'theme', value: 'dark' })).toEqual({ ok: { key: 'theme', value: 'dark', was: 'system', changed: true } })
    expect(useSettings.getState().theme).toBe('dark')
    expect(await answer('set_setting', { key: 'theme', value: 'dark' })).toEqual({ ok: { key: 'theme', value: 'dark', was: 'dark', changed: false } })
    expect(await answer('set_setting', { key: 'transparency', value: 'glass' })).toMatchObject({ ok: { value: 'glass', was: 'frost', changed: true } })
    expect(await answer('set_setting', { key: 'transparency', value: { see_through: 85, blur: 25 } })).toMatchObject({ ok: { value: { see_through: 85, blur: 25 }, was: 'glass' } })
    expect(await answer('set_setting', { key: 'text-size', value: 1.2 })).toMatchObject({ ok: { value: 1.2, was: 1, changed: true } })
  })

  it('refuse by name a setting that this app does not keep, and never one off the allowlist', async () => {
    for (const key of ['notifications', 'new-design', 'hooks', 'open-at-login']) {
      const refused = await answer('set_setting', { key, value: true })
      expect(refused, key).toMatchObject({ error: { code: 'unsupported' } })
      expect(JSON.stringify(refused)).toContain(key)
    }
    expect(await answer('read_settings', { keys: ['theme', 'notifications', 'open-at-login'] })).toEqual({ ok: { settings: [{ key: 'theme', value: 'system' }, { key: 'notifications', unsupported: true }, { key: 'open-at-login', unsupported: true }] } })
  })

  it('show a proposed interface at once, read it and undo it by its change_id, never waiting for the person', async () => {
    const proposed = await answer('propose_interface', { change: { dark: { main: '#101014' } }, why: 'Calmer at night.' })
    expect(proposed).toEqual({ ok: { shown: true, refusals: [], change_id: expect.stringMatching(/^ic_/) } })
    expect(await answer('read_interface', {})).toEqual({ ok: { worn: null, pending: true } })
    const id = (proposed as { ok: { change_id: string } }).ok.change_id
    expect(await answer('undo_interface', { change_id: id })).toEqual({ ok: { change_id: id, changed: true } })
    expect(await answer('undo_interface', { change_id: id })).toEqual({ ok: { change_id: id, changed: false } })
    expect(await answer('read_interface', {})).toEqual({ ok: { worn: null, pending: false } })
    expect(await answer('undo_interface', {})).toMatchObject({ error: { code: 'bad_input' } })
    expect(await answer('propose_interface', { change: { dark: { nowhere: '#000000' } }, why: 'x' })).toEqual({
      ok: { shown: false, refusals: [{ code: 'unknown_token', at: 'dark.nowhere', message: expect.any(String) }] },
    })
  })

  it('refuse at once, by name, what this app does not do yet and what it does not know', async () => {
    for (const [command, name] of [['theme_layout', 'layout.theme'], ['fold_projects', 'project.fold'], ['create_project', 'project.create'], ['link_folder', 'project.link_folder'], ['unlink_folder', 'project.unlink_folder'], ['newer_command', 'newer_command']]) {
      const refused = await answer(command!, {})
      expect(refused, command).toMatchObject({ error: { code: 'unsupported' } })
      expect(JSON.stringify(refused)).toContain(name)
    }
    expect(await answer('toString', {})).toMatchObject({ error: { code: 'unsupported' } })
  })
})

describe('the requests', () => {
  it('answer each one once, also when it comes again after a reconnect', async () => {
    const { takeWindowCommand } = await import('./take')
    sent.length = 0
    const request = { id: 'ui_1', session: 's1', feature: 'window', command: 'set_setting', args: { key: 'theme', value: 'light' } } as const
    takeWindowCommand(request)
    takeWindowCommand(request)
    await vi.waitFor(() => expect(sent).toHaveLength(2))
    const answer = { key: 'theme', value: 'light', was: 'system', changed: true }
    expect(sent).toEqual([
      { call: 'answerUiRequest', args: { request: 'ui_1', answer } },
      { call: 'answerUiRequest', args: { request: 'ui_1', answer } },
    ])
  })

  it('refuse in words that start with the code, as the agent reads them', async () => {
    const { takeWindowCommand } = await import('./take')
    sent.length = 0
    takeWindowCommand({ id: 'ui_2', session: 's1', feature: 'window', command: 'fold_projects', args: { folded: true } })
    await vi.waitFor(() => expect(sent).toHaveLength(1))
    expect(sent[0]).toMatchObject({ call: 'answerUiRequest', args: { request: 'ui_2', error: expect.stringMatching(/^unsupported: project\.fold /) } })
    expect(sent[0]).not.toHaveProperty('args.answer')
  })
})
