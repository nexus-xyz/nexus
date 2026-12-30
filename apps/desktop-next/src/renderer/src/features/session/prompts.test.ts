import { expect, it } from 'vitest'
import type { Prompt } from '@/models/sessions'
import { cardOf } from '@/features/voice/relay'
import { asksToAct, forPerson, inRow, isSignIn } from './prompts'
import { isQuestion } from './questions'

/** As the engine sends it (docs/protocol, "Turns and prompts"). */
const waits = { requestId: 'signin_tu_1', kind: 'signIn', agent: 'codex', summary: 'Sign in to ChatGPT to start this session.', options: [] } as Prompt
const command = { requestId: 'rq_1', kind: 'approval', summary: 'Run `npm test`', options: [{ decision: 'allow', label: 'Allow' }], ask: { id: 't_1', tool: 'Bash', input: { command: 'npm test' } } } as unknown as Prompt

it('a start that waits for a sign-in is for the person, and is no request to allow', () => {
  expect([isSignIn(waits), forPerson(waits), isQuestion(waits), inRow(waits)]).toEqual([true, true, false, false])
  // Escape still stops the start. Beside a request it does not.
  expect(asksToAct([waits])).toBe(false)
  expect(asksToAct([waits, command])).toBe(true)
})
it('voice says it and never answers it', () => {
  expect(cardOf(waits)).toMatchObject({ summary: 'Sign in to ChatGPT to start this session.', special: true })
})
