import { expect, it } from 'vitest'
import type { Prompt } from '@/models/sessions'
import { cardOf } from './relay'

it('voice says that a start waits for a sign-in, and never answers it', () => {
  const waits = { requestId: 'signin_tu_1', kind: 'signIn', agent: 'codex', summary: 'Sign in to ChatGPT to start this session.', options: [] } as Prompt
  expect(cardOf(waits)).toMatchObject({ summary: 'Sign in to ChatGPT to start this session.', special: true })
})
