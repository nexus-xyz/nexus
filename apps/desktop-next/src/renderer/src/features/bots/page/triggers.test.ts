import type { TriggerRequest } from '@shared/rest/bots'
import { beforeEach, expect, test, vi } from 'vitest'
import { write } from './triggers'
import { changeOf } from './BotChips'

const call = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call, on: () => () => {}, platform: () => ({ has: { desktop: true }, os: 'linux' }) }))
beforeEach(() => void call.mockReset())

const trigger = { kind: 'github', prompt: 'Look' } as TriggerRequest

test('triggers are written one after the other, and the first refusal stops the rest', async () => {
  call.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('No.'))
  await expect(write('b', [{ kind: 'put', id: '1', trigger }, { kind: 'post', trigger }, { kind: 'delete', id: '2' } ])).rejects.toThrow('No.')
  expect(call.mock.calls.map(([name]) => name)).toEqual(['bots.setTrigger', 'bots.addTrigger'])
})

test('another agent starts on its own model and level, and a cleared one is the agent’s own', () => {
  expect(changeOf({ agent: 'codex' })).toEqual({ agent: 'codex', effort: null, model: null })
  expect(changeOf({ agent: 'claude' }).agent).toBe('claude-code')
  expect(changeOf({ effort: '' })).toEqual({ effort: null })
  expect(changeOf({ fast: true })).toEqual({ fast: true })
  expect(changeOf({ model: 'm', payer: 'gateway' })).toEqual({ model: 'm', pays: 'credits' })
  expect(changeOf({ model: 'm', payer: 'subscription' })).toEqual({ model: 'm', pays: 'plan' })
})
