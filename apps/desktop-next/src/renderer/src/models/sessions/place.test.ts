import { beforeEach, expect, it, vi } from 'vitest'

const world = vi.hoisted(() => ({ localEngine: true, call: vi.fn() }))
vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: world.localEngine } }) }))
vi.mock('@/services/core', () => ({ core: () => ({ call: world.call }) }))
const { askStart, autoOf, placed, withAuto } = await import('./place')

const LOCAL = { value: { kind: 'local' }, name: 'This computer' }
const CLOUD = { value: { kind: 'cloud' }, name: 'Cloud machine' }

beforeEach(() => {
  world.call.mockReset().mockResolvedValue({ start: { mode: { value: 'default', from: 'person' } }, choices: { where: [LOCAL, CLOUD], mode: [] } })
})

it('starts in the cloud from a browser, and offers no "This computer"', async () => {
  world.localEngine = false
  const { choices } = await askStart('cloud', { project: 'p', text: '' })
  expect(world.call).toHaveBeenCalledWith('resolveSessionStart', { project: 'p', text: '', where: { kind: 'cloud' } })
  expect(choices.where).toEqual([CLOUD])
})

it('leaves the place to the server in the installed app', async () => {
  world.localEngine = true
  const { choices } = await askStart('cloud', { project: 'p', text: '' })
  expect(world.call).toHaveBeenCalledWith('resolveSessionStart', { project: 'p', text: '' })
  expect(choices.where).toEqual([LOCAL, CLOUD])
})

it('keeps a machine that was picked', () => {
  world.localEngine = false
  expect(placed({ where: { kind: 'cloud', machine: 'm1' } } as const).where).toEqual({ kind: 'cloud', machine: 'm1' })
})

const answer = (value: string, from: string, modes = ['plan', 'default', 'auto', 'bypassPermissions']) => ({ start: { mode: { value, from } }, choices: { mode: modes.map((value) => ({ value, name: value })) } }) as never
it('starts in Auto where nobody chose, and says so to the server', () => {
  for (const usual of ['default', 'plan', 'auto']) {
    const start = withAuto(answer(usual, 'default'))
    expect(start.start.mode).toEqual({ value: 'auto', from: 'default' })
    expect(autoOf(start)).toEqual({ mode: 'auto' })
  }
})
it('leaves an agent without Auto at what it does by itself, and picks nothing freer', () => {
  const start = withAuto(answer('default', 'default', ['default', 'acceptEdits', 'bypassPermissions']))
  expect(start.start.mode.value).toBe('default')
  expect(autoOf(start)).toEqual({})
})
it('keeps what the person, the project or the organization chose', () => {
  for (const from of ['person', 'project', 'policy', 'asked']) {
    const start = withAuto(answer('default', from))
    expect(start.start.mode).toEqual({ value: 'default', from })
    expect(autoOf(start)).toEqual({})
  }
})
