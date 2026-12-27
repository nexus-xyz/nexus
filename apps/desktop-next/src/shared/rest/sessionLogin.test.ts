import { expect, it, vi } from 'vitest'
import { GatewayError } from '../gateway'
import handlers from './sessionLogin'

it('reads the login of a session, or none', async () => {
  const read = (answer: unknown) => handlers['sessionLogin.read']!({ session: 'cs_1' }, { get: async () => answer } as never)
  expect(await read({ loginId: 'pln_1', canChange: true })).toEqual({ id: 'pln_1', canChange: true })
  expect(await read({ loginId: null, canChange: false })).toBeNull()
})
it('changes it, and says a refusal in our words', async () => {
  const put = vi.fn(async (): Promise<unknown> => ({ loginId: 'pln_2', canChange: true }))
  const change = () => handlers['sessionLogin.change']!({ session: 'cs_1', agent: 'claude', login: 'pln_2' }, { put } as never)
  expect(await change()).toEqual({ id: 'pln_2', canChange: true })
  expect(put).toHaveBeenCalledWith('/v1/sessions/cs_1/plan-login', { loginId: 'pln_2' })
  put.mockRejectedValue(new GatewayError('login', 409, 'plan_login_start_only', null))
  await expect(change()).rejects.toThrow('Start a new session to use this account.')
})
