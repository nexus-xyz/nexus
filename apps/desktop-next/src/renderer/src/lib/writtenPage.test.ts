import { expect, test } from 'vitest'
import { writtenPage } from './writtenPage'

const call = (name: string, output: string, state = 'done') => writtenPage({ name, output, state })
const answer = JSON.stringify({ page: { id: 'pag_1', title: 'Q3 spend' }, version: { version: 1 } }, null, 2)

test('a page tool’s answer names the page, also as content blocks and before the View it line', () => {
  const page = { id: 'pag_1', title: 'Q3 spend' }
  expect(call('mcp__nexus__createPage', answer)).toEqual(page)
  expect(call('mcp__nexus__writePageVersion', JSON.stringify([{ type: 'text', text: answer }]))).toEqual(page)
  expect(call('mcp__nexus__createPage', `${answer}\nView it: https://app.nexus.test/app?next=/pages/pag_1`)).toEqual(page)
})

test('a command that publishes is read by its View it line', () => {
  expect(call('Bash', 'Published.\n  View it: https://nexus.example.com/a/pag_2\n')).toEqual({ id: 'pag_2' })
})

test('a failed or running call, another server’s tool or another address names no page', () => {
  expect(call('mcp__nexus__createPage', answer, 'failed')).toBeUndefined()
  expect(call('mcp__nexus__createPage', answer, 'running')).toBeUndefined()
  expect(call('mcp__other__createPage', answer)).toBeUndefined()
  expect(call('Bash', 'View it: https://example.com/docs')).toBeUndefined()
  expect(call('mcp__nexus__createPage', JSON.stringify({ page: { id: '../etc' } }))).toBeUndefined()
})
