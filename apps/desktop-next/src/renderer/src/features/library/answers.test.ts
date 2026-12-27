import { expect, test } from 'vitest'
import type { Row } from '@/models/sessions'
import { answersIn, changeRequest, prompt } from './answers'

const page = { id: 'pag_1', title: 'Spend', version: 3 }
const asked = (id: string, more: object = {}): Row => ({ kind: 'user', key: id, text: prompt(page, id, 'Split by team?'), images: [], ...more })
const text = (said: string): Row => ({ kind: 'text', key: said, text: said })
const end = (status = 'completed', error?: string): Row => ({ kind: 'end', key: 'e', seq: 1, status, error })

test('the message names its comment, the page, the version and the passage', () => {
  const said = prompt(page, 'pcm_1', 'Why?', { quote: ' by team ' })
  expect(said.startsWith('[page comment pcm_1]\nA comment on the Nexus page "Spend" (pag_1, version 3). It is on this passage: "by team"\n')).toBe(true)
  expect(said.endsWith('[change for the session]\n\nWhy?')).toBe(true)
  expect(prompt(page, 'pcm_1', 'Why?', { quote: '  ' })).not.toContain('passage')
  expect(prompt(page, 'pcm_1', 'Why?', { pin: { board: 'Welcome', x: 1, y: 2, layer: 'Title' } })).toContain('It is on the board "Welcome", on "Title".')
})

test('each comment gets what was said until its turn ended', () => {
  const answers = answersIn([asked('a'), text('One.'), text('Two.'), end(), asked('b'), text('So far')])
  expect(answers.get('a')).toEqual({ state: 'answered', text: 'One.\n\nTwo.', change: false })
  expect(answers.get('b')).toEqual({ state: 'working' })
})

test('an answer that asks for a change says so without the line', () => {
  expect(answersIn([asked('a'), text('I split it.\n[change for the session]'), end()]).get('a')).toEqual({ state: 'answered', text: 'I split it.', change: true })
})

test('a stopped, a failed and an empty turn say why', () => {
  const why = (...rows: Row[]) => answersIn([asked('a'), ...rows]).get('a')
  expect(why(end('interrupted'))).toEqual({ state: 'failed', why: 'It was stopped.' })
  expect(why(end())).toEqual({ state: 'failed', why: "Nexus didn't answer." })
  expect(why(end('error', 'No credit left.'))).toEqual({ state: 'failed', why: 'No credit left.' })
  expect(answersIn([asked('a', { sending: 'failed', error: 'Refused.' })]).get('a')).toEqual({ state: 'failed', why: 'Refused.' })
})

test('what the person typed in the side chat answers no comment', () => {
  const answers = answersIn([asked('a'), text('One.'), end(), { kind: 'user', key: 'u', text: 'And [page comment b]?', images: [] }, text('Two.'), end()])
  expect([...answers.keys()]).toEqual(['a'])
})

test('the session gets the comment as a quote and what will change', () => {
  const said = changeRequest(page, 'Split\nby team', 'I split it.')
  expect(said).toContain('writePageVersion')
  expect(said).toContain('> Split\n> by team')
  expect(said.endsWith('will change:\nI split it.')).toBe(true)
})
