import { expect, it, vi } from 'vitest'
import { GatewayError } from '../gateway'
import handlers from './planStart'

it('starts on the plan, and names the login that pays in the same request', async () => {
  const post = vi.fn(async () => ({ id: 'cs_1' }))
  expect(await handlers['planStart.run']!({ project: 'prj_1', agent: 'claude', login: 'pln_1', model: 'claude-opus-5-6', text: 'Go', key: 'k' }, { post } as never)).toEqual({ session: 'cs_1' })
  expect(post).toHaveBeenCalledTimes(1)
  expect(post).toHaveBeenCalledWith('/v1/sessions', expect.objectContaining({ payer: 'plan', planAccount: 'pln_1', projectId: 'prj_1', prompt: 'Go', idempotencyKey: 'k' }))
})
it('a session with no project names none', async () => {
  const post = vi.fn(async (_: string, _body: Record<string, unknown>) => ({ id: 'cs_1' }))
  await handlers['planStart.run']!({ project: '', agent: 'codex', login: 'pln_3', text: 'Go', key: 'k' }, { post } as never)
  const [, body] = post.mock.calls[0]!
  expect(body).toMatchObject({ payer: 'plan', planAccount: 'pln_3' })
  // As it goes over the wire: an empty name would be a mistake to the server.
  expect(Object.keys(JSON.parse(JSON.stringify(body)) as object)).not.toContain('projectId')
})
it('sends the files of the first message, and no empty list', async () => {
  const post = vi.fn(async (_: string, _body: Record<string, unknown>) => ({ id: 'cs_1' }))
  await handlers['planStart.run']!({ project: 'p', agent: 'claude', login: 'pln_1', text: 'Look', attachments: ['up_1', 'up_2'], key: 'k' }, { post } as never)
  await handlers['planStart.run']!({ project: 'p', agent: 'claude', login: 'pln_1', text: 'Go', attachments: [], key: 'k2' }, { post } as never)
  expect(post.mock.calls[0]![1]).toMatchObject({ prompt: 'Look', attachments: ['up_1', 'up_2'] })
  expect(post.mock.calls[1]![1]).not.toHaveProperty('attachments')
})
it('says a refusal in our words, and keeps what tells whether to send it again', async () => {
  const refuse = (status: number, code: string) => handlers['planStart.run']!({ project: 'p', agent: 'claude', login: 'pln_1', text: 'Go', key: 'k' }, { post: async () => Promise.reject(new GatewayError('login', status, code, null)) } as never)
  await expect(refuse(409, 'plan_login_start_only')).rejects.toMatchObject({ message: 'Start a new session to use this account.', status: 409 })
  await expect(refuse(503, 'not_configured')).rejects.toMatchObject({ message: expect.stringContaining('a problem on its servers'), status: 503 })
  await expect(refuse(409, 'plan_login_other_start')).rejects.toMatchObject({ code: 'plan_login_other_start' })
})
it('a start that the server had before is its session, none, or not known', async () => {
  const had = (nexus?: object) => handlers['planStart.run']!({ project: 'p', agent: 'claude', login: 'pln_1', text: 'Go', key: 'k' }, { post: async () => Promise.reject(new GatewayError('before', 409, 'plan_login_other_start', { error: { code: 'plan_login_other_start', ...(nexus && { nexus }) } })) } as never)
  expect(await had({ sessionId: 'cs_9' })).toEqual({ session: 'cs_9', before: true })
  await expect(had({ sessionId: null })).rejects.toMatchObject({ code: 'plan_login_none_started', status: 409 })
  await expect(had({})).rejects.toMatchObject({ code: 'plan_login_other_start' })
  await expect(had()).rejects.toMatchObject({ code: 'plan_login_other_start' })
})
it('says that a start was under way when its person stopped everything', async () => {
  await expect(handlers['planStart.run']!({ project: 'p', agent: 'claude', text: 'Go', key: 'k' }, { post: async () => Promise.reject(new GatewayError('login', 409, 'plan_login_session_stopped', null)) } as never)).rejects.toMatchObject({ message: expect.stringContaining('Try again to start a new one.'), status: 409 })
})
