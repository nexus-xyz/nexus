import { expect, it } from 'vitest'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import { noRepository, startWords } from './starting'

it('says what happened to a start and what to do', () => {
  expect(startWords(new CallError('timedOut', 'No answer in time.'), 'cloud')).toMatch(/may have started/)
  expect(startWords(new CallError('notConnected', 'Not connected.'), 'local')).toMatch(/this computer/)
  expect(startWords(new CallError('refused', 'Out of credits.'), 'cloud')).toBe('Out of credits.')
})

it('names the agent that a refused model runs on, when the server does', () => {
  const refused = (more: object) => startWords(new CallError('refused', 'No.', { code: 'start_refused', type: 'invalid_request_error', message: 'No.', param: 'model', nexus: { reason: 'agent_model_mismatch', ...more } } as never), 'cloud')
  expect(refused({ modelAgent: 'codex' })).toBe('This model runs on Codex. Pick Codex, or another model.')
  expect(refused({})).toBe("This agent can't run this model. Pick another agent or model.")
})

it('says that a cloud session needs a repository', () => {
  const bare = new CallError('refused', 'This project has no repository yet; add one', { code: 'start_refused', type: 'invalid_request_error', message: 'x', param: 'project', nexus: { reason: 'project_has_no_repos' } } as never)
  expect(startWords(bare, 'cloud')).toBe('This project has no repository yet. A cloud session needs one.')
  expect([noRepository(bare), noRepository(new CallError('refused', 'No.'))]).toEqual([true, false])
})
