import { expect, it } from 'vitest'
import type { Prompt } from '@/models/sessions'
import { nextStep, questionsOf, receipt } from './questions'

const questions = questionsOf({
  ask: { input: { questions: [{ id: 'registry', question: 'Which registry?', header: 'Registry', options: [{ label: 'npm' }] }, { id: 'code', question: 'The code?', isSecret: true }] } },
} as unknown as Prompt)

it('never writes a private answer into the history', () => {
  const answers = { registry: ['npm'], code: ['123456'] }
  expect(questions.map(({ secret }) => secret)).toEqual([false, true])
  expect(receipt(questions, answers)).toBe('Which registry?\nnpm\n\nThe code?\nPrivate answer submitted')
  expect(receipt([questions[1]!], answers)).toBe('Private answer submitted')
})

it('goes to the next question without an answer, then to the review', () => {
  expect(nextStep(questions, { registry: ['npm'] }, 0)).toBe(1)
  expect(nextStep(questions, { registry: ['npm'], code: ['1'] }, 0)).toBe(2)
})
