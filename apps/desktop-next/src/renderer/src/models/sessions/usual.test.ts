import { beforeEach, expect, it, vi } from 'vitest'

const world = vi.hoisted(() => ({ call: vi.fn(), refuse: false }))
vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }), call: async () => null }))
vi.mock('@/services/core', () => ({ core: () => ({ call: world.call }) }))
const { askUsual, keepUsual } = await import('./usual')

const choice = (...values: string[]) => values.map((value) => ({ value, name: value }))
const MODELS: Record<string, string[]> = { claude: ['sonnet', 'opus'], codex: ['sol', 'luna'] }
/** What the project or the organization says by itself. */
let fixed: Record<string, { value: unknown; from: string }> = {}
let modes = ['default', 'auto', 'bypassPermissions']

/** An engine as the real one: what is asked counts, then the project's, then its own default. */
function resolve(_method: string, asked: Record<string, unknown>) {
  if (world.refuse && asked.effort) throw new Error('refused')
  const field = (name: string, usual: unknown) => (asked[name] != null ? { value: asked[name], from: 'asked' } : (fixed[name] ?? { value: usual, from: 'default' }))
  const agent = field('agent', 'claude')
  return {
    start: { where: { value: { kind: 'local' }, from: 'default' }, agent, model: field('model', null), effort: field('effort', null), mode: field('mode', 'default'), worktree: field('worktree', true) },
    choices: { where: [], agent: choice('claude', 'codex'), model: choice(...MODELS[agent.value as string]!), effort: choice('low', 'high'), mode: choice(...modes), worktree: [false, true] },
  }
}
const ask = (chosen = {}) => askUsual('local', { project: 'p', text: '', ...chosen })
const begin = async (chosen = {}) => keepUsual(await ask(chosen), chosen)
const values = async (chosen = {}) => {
  const { start } = await ask(chosen)
  return [start.agent.value, start.model.value, start.effort.value, start.mode.value, start.worktree.value]
}

beforeEach(async () => {
  world.call.mockReset().mockImplementation(async (method, asked) => resolve(method, asked))
  world.refuse = false
  fixed = {}
  modes = ['default', 'auto', 'bypassPermissions']
  // Back to the defaults for both agents.
  for (const agent of ['codex', 'claude']) await begin({ agent, model: undefined, effort: undefined, mode: undefined, worktree: true })
})

it('starts the next session as the last one, for each agent on its own', async () => {
  await begin({ agent: 'codex', model: 'luna', effort: 'high', worktree: false })
  expect(await values()).toEqual(['codex', 'luna', 'high', 'auto', false])
  await begin({ agent: 'claude', model: 'opus', mode: 'default' })
  expect(await values()).toEqual(['claude', 'opus', null, 'default', false])
  expect(await values({ agent: 'codex' })).toEqual(['codex', 'luna', 'high', 'auto', false])
})

it('says to the engine what it shows', async () => {
  await begin({ agent: 'codex', model: 'luna', effort: 'high', worktree: false })
  expect((await ask()).usual).toEqual({ agent: 'codex', model: 'luna', effort: 'high', worktree: false })
})

it('goes back to the default when the person picks it', async () => {
  await begin({ model: 'opus', effort: 'high' })
  expect(await values({ effort: undefined })).toEqual(['claude', 'opus', null, 'auto', true])
  await begin({ effort: undefined })
  expect(await values()).toEqual(['claude', 'opus', null, 'auto', true])
})

it('takes an effort along only with its model', async () => {
  await begin({ model: 'opus', effort: 'high' })
  expect(await values({ model: 'sonnet' })).toEqual(['claude', 'sonnet', null, 'auto', true])
})

it('lets the project and the organization win', async () => {
  await begin({ agent: 'codex', model: 'luna', mode: 'bypassPermissions', worktree: false })
  fixed = { agent: { value: 'codex', from: 'project' }, model: { value: 'sol', from: 'project' }, mode: { value: 'default', from: 'policy' }, worktree: { value: true, from: 'project' } }
  expect(await values()).toEqual(['codex', 'sol', null, 'default', true])
})

it('never asks for a permission that is not offered here', async () => {
  await begin({ mode: 'bypassPermissions' })
  modes = ['default', 'auto']
  expect((await values())[3]).toBe('auto')
})

it('leaves the worktree of a review and of a picked branch alone', async () => {
  await begin({ worktree: false })
  expect((await values({ base: 'main' }))[4]).toBe(true)
  await begin({ review: 'https://github.com/a/b/pull/1', worktree: true })
  expect((await values())[4]).toBe(false)
})

it('starts without the usual choices when they are refused', async () => {
  await begin({ model: 'opus', effort: 'high' })
  world.refuse = true
  expect(await values()).toEqual(['claude', null, null, 'auto', true])
})

it('uses the project folder for Local unless the person or project chose a worktree', async () => {
  const where = { kind: 'local' }
  expect((await values({ where }))[4]).toBe(false)
  expect((await values({ where, worktree: true }))[4]).toBe(true)
  fixed = { worktree: { value: true, from: 'project' } }
  expect((await values({ where }))[4]).toBe(true)
})
